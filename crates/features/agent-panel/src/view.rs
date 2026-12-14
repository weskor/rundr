//! The panel as the window draws it: the head (who said it, when, the switch between the space's agents, the close button) over a scroller that holds the spec's tree.
//!
//! Every component is a view of the window's own: a Stack is a column on a spacing token, a Markdown is what draws the Overview's description (the text goes through `rundr_change::safe::sanitize`
//! first and its links through the opener's rules), a Button is one of `rundr-ui`'s presets by its tone (Buttons that follow each other sit in one row, wrapping), a Pick is the kit's radio rows (check
//! rows with `multiple`) with the option's detail under its label, an Input is the kit's field. A spec that asks and has no Button gets one **Send** at the end. The controls are Tab stops with a
//! visible ring; they are live only while the form's machine says so ([`crate::machine::State::is_live`]). An entry that fails the check draws one line instead of anything of it.

use opencode_ui::focus::FocusExt as _;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::markdown_style;
use rundr_change::safe;
use rundr_show::{Checked, Choice, Entry, Gap, Node, Part, Tone};
use rundr_ui::buttons::{self, CONTROL_H};
use rundr_ui::tokens::{self, radius, space, ty};
use rundr_ui::mermaid_view::{self, Panes};
use rundr_ui::mermaid;
use rundr_ui::{caveat, scrolls, theme, when};
use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Markdown, TextArea, TextInput};
use rune_theme_opencode::icons as ic;

use crate::form::{Form, SEND_KEY};
use crate::pick_row::{Row, pick_row};
use crate::plan::Plan;
use crate::{AgentPanelHost, choose, clear, entries, in_view, open_link, send};

/// How wide the panel is taken to be before its first layout (a region's usual width): a diagram is laid out for the width it is told, and the first frame is the only one that does not know it.
const UNKNOWN_W: f32 = 600.0;

/// The key of the panel's scroller.
pub const SCROLL: &str = "agent-scroll";

/// What a spec's controls need to be drawn and to answer: the form, and whether it may be pressed.
struct Ctx<'a> {
    p: &'static Pal,
    k: &'a Kit,
    terminal: &'a str,
    /// The number of the showing the controls are drawn for: a press answers that showing or nothing.
    seq: u64,
    form: &'a Form,
    live: bool,
    /// The spec has no Button: Enter in a Pick submits it.
    submits: bool,
    /// The width the Markdown has to draw code and tables in.
    width: f32,
    /// The space the panel is in, and the zoom of the showing's diagrams (kept in the showing's form, not in the one an answered showing draws its controls from).
    space: &'a str,
    diagrams: &'a Panes,
}

/// The panel's content: the head, then the body in a scroller.
pub fn content<H: AgentPanelHost>(s: &H, k: &Kit) -> El {
    let p = theme::pal(k.dark);
    let Some(space) = s.active_space() else { return empty(k, "Nothing to show.") };
    let Some(entry) = in_view(s, space) else { return empty(k, "Nothing is shown now.") };
    let all = entries(s, space);
    let name = s.agent_name(&entry.terminal);
    let head = head::<H>(s, p, k, entry, &name, space, &all);
    let body = match s.agent().plans.get(&entry.terminal, entry.seq) {
        // The snapshot was read this frame and the poll has not planned it yet: the next frame draws it.
        None => col().key("agent-body"),
        Some(Plan::Unshowable) => notice(k, "agent-unshowable", &format!("{name} sent something rundr could not show.")),
        Some(Plan::Show { spec, answered, ended }) => {
            let laid = s.panel_width();
            let width = ((if laid > 0.0 { laid } else { UNKNOWN_W }) - 2.0 * space::S6).max(200.0);
            let form = s.agent().forms.get(&entry.terminal).filter(|f| f.seq == entry.seq);
            let live = form.is_some_and(|f| f.state.is_live());
            // Once it was answered the controls show what was sent, not what the form held.
            let sent_form = answered.as_ref().map(|sent| Form::of_answer(entry.seq, &sent.answer));
            let stray;
            let form = match (sent_form.as_ref(), form) {
                (Some(f), _) | (None, Some(f)) => f,
                (None, None) => {
                    stray = Form::new(entry.seq);
                    &stray
                }
            };
            let none = Panes::default();
            let diagrams = s.agent().forms.get(&entry.terminal).filter(|f| f.seq == entry.seq).map_or(&none, |f| &f.diagrams);
            let cx = Ctx { p, k, terminal: &entry.terminal, seq: entry.seq, form, live, submits: !spec.has_button(), width, space, diagrams };
            let mut body = col().key("agent-body").w_full().gap(space::S5).child(node::<H>(&cx, spec.root()));
            if spec.asks() && !spec.has_button() {
                body = body.child(buttons_row(vec![send_button::<H>(&cx, spec)]));
            }
            if let Some(why) = form.state.refusal() {
                body = body.child(refusal(k, why));
            }
            if let Some(sent) = answered {
                body = body.child(quiet(k, "agent-sent", format!("Sent to {name} \u{b7} {}", sent.label)));
            }
            if *ended {
                body = body.child(quiet(k, "agent-ended", format!("{name}\u{2019}s terminal has ended.")));
            }
            body
        }
    };
    let c = tokens::colors(k.dark);
    let scroller = scrolls::area(p, SCROLL, scrolls::Cue::Body, col().w_full().grow(1.0).shrink().min_h(0.0), el().w_full().px(space::S6).py(space::S5).child(body));
    col().key("agent-panel").w_full().h_full().min_h(0.0).child(head).child(tokens::border::rule_h(c.border).key("agent-head-rule")).child(scroller)
}

fn empty(k: &Kit, said: &str) -> El {
    el().key("agent-nothing").w_full().px(space::S6).py(space::S5).child(text(said.to_owned()).font(ty::UI).color(tokens::colors(k.dark).muted).wrap())
}

/// A line of the muted words.
fn quiet(k: &Kit, key: &str, said: String) -> El {
    text(said).key(key.to_owned()).font(ty::UI_SMALL).color(tokens::colors(k.dark).muted).wrap().selectable(true)
}

/// The caveat line over what is not drawn: the mark and one line.
fn notice(k: &Kit, key: &str, said: &str) -> El {
    row().key(key.to_owned()).w_full().gap(space::S3).items_start().child(caveat::mark(k, "agent-unshowable-mark", said)).child(text(said.to_owned()).font(ty::UI_SMALL).color(tokens::colors(k.dark).muted).wrap().shrink().min_w(0.0))
}

/// The engine's words for the answer it did not take.
fn refusal(k: &Kit, why: &str) -> El {
    text(format!("Not sent: {why}")).key("agent-refused").font(ty::UI_SMALL).color(tokens::colors(k.dark).danger_text).wrap().selectable(true)
}

// ---- the head ----------------------------------------------------------------------------------------------------------------------------

/// The head: the agent's name and when it showed this, the close button, and under them the switch while several terminals of the space show something.
fn head<H: AgentPanelHost>(s: &H, p: &'static Pal, k: &Kit, entry: &Entry, name: &str, space: &str, all: &[&Entry]) -> El {
    let c = tokens::colors(k.dark);
    let terminal = entry.terminal.clone();
    let words = col()
        .key("agent-who")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(text(name.to_owned()).font(ty::UI_MED).color(c.text).single_line().truncate_fade().key("agent-name"))
        .child(when::stamp(ty::UI_SMALL, c.muted, entry.at as i64, s.now_ms()).key("agent-when"));
    let close = buttons::member(buttons::icon_button(p, "agent-close", &ic::XMARK_SMALL, &format!("Clear what {name} shows"), CONTROL_H, false), p).help(format!("Clear what {name} shows: ends its wait for an answer")).on_press(move |h: &mut H, _tx: &mut Tx| clear(h, &terminal));
    let mut head = col().key("agent-head").w_full().px(space::S6).py(space::S4).gap(space::S4).child(row().w_full().gap(space::S4).center_y().child(words).child(close));
    if all.len() > 1 {
        head = head.child(switch::<H>(s, p, k, entry, space, all));
    }
    head
}

/// The agents of the space, one chip each, the one in view marked; a choice stays for the space until its content goes.
fn switch<H: AgentPanelHost>(s: &H, p: &'static Pal, k: &Kit, entry: &Entry, space: &str, all: &[&Entry]) -> El {
    let c = tokens::colors(k.dark);
    let names: Vec<String> = all.iter().map(|e| s.agent_name(&e.terminal)).collect();
    let mut chips = row().key("agent-switch").w_full().flex_wrap().gap(space::S2).center_y();
    for (i, e) in all.iter().enumerate() {
        let (terminal, here, space) = (e.terminal.clone(), e.terminal == entry.terminal, space.to_owned());
        // Two agents of one name are told apart by their place in the list.
        let said = if names.iter().filter(|n| **n == names[i]).count() > 1 { format!("{} {}", names[i], names.iter().take(i + 1).filter(|n| **n == names[i]).count()) } else { names[i].clone() };
        let chip = row()
            .key(format!("agent-switch-{}", e.terminal))
            .h(space::H_SMALL)
            .px(space::S4)
            .center()
            .radius(radius::CONTROL)
            .fill(if here { c.layer2 } else { rune::Color::TRANSPARENT })
            .hover(if here { c.layer2 } else { c.hover })
            .role("tab")
            .label(said.clone())
            .focusable(true)
            .press_on_return()
            .focus_selected(here)
            .focus_inset(p)
            .child(text(said).font(ty::UI_SMALL).color(if here { c.text } else { c.muted }).single_line())
            .on_press(move |h: &mut H, _tx: &mut Tx| choose(h, &space, &terminal));
        chips = chips.child(chip);
    }
    rundr_ui::roving::tabs(chips, "Agents of this space")
}

// ---- the body ----------------------------------------------------------------------------------------------------------------------------

fn gap(gap: Gap) -> f32 {
    match gap {
        Gap::S => space::S4,
        Gap::M => space::S6,
        Gap::L => space::S7,
    }
}

fn node<H: AgentPanelHost>(cx: &Ctx, n: &Node) -> El {
    match &n.part {
        Part::Stack { gap: g, children } => stack::<H>(cx, n, *g, children),
        Part::Markdown { text } => markdown::<H>(cx, &n.key, text),
        Part::Button { label, tone, .. } => button::<H>(cx, &n.key, label, *tone),
        Part::Pick { label, options, multiple } => pick::<H>(cx, &n.key, label.as_deref(), options, *multiple),
        Part::Input { label, placeholder, multiline } => input::<H>(cx, &n.key, label, placeholder.as_deref(), *multiline),
    }
}

/// A Stack: its children one under another, and Buttons that follow each other in one row that wraps.
fn stack<H: AgentPanelHost>(cx: &Ctx, n: &Node, g: Gap, children: &[Node]) -> El {
    let mut out = col().key(format!("agent-{}", n.key)).w_full().gap(gap(g));
    let mut run: Vec<El> = Vec::new();
    for child in children {
        if matches!(child.part, Part::Button { .. }) {
            run.push(node::<H>(cx, child));
            continue;
        }
        if !run.is_empty() {
            out = out.child(buttons_row(std::mem::take(&mut run)));
        }
        out = out.child(node::<H>(cx, child));
    }
    if !run.is_empty() {
        out = out.child(buttons_row(run));
    }
    out
}

fn buttons_row(buttons: Vec<El>) -> El {
    row().w_full().flex_wrap().gap(space::S4).center_y().children(buttons)
}

/// What the agent wrote as Markdown: the Overview's description's style, the text made safe first, a link only through the opener's rules. A fenced ```` ```mermaid ```` block is a diagram
/// (`rundr_ui::mermaid_view`, with the Overview's caps and its way of showing one that is not drawn): the text is cut at each one and the Markdown draws what is between. The diagrams
/// are named by the element's key, and their zoom is kept in the showing's form.
fn markdown<H: AgentPanelHost>(cx: &Ctx, key: &str, source: &str) -> El {
    let p = cx.p;
    let style = markdown_style(p, p.text, cx.width);
    let safe = safe::sanitize(source, "");
    let safe = mermaid::guard(&safe).unwrap_or(safe);
    let draw = |markdown: String, name: String| {
        let drawn = markdown.clone();
        Markdown::new(markdown)
            .style(style.clone())
            .autolink(false)
            .tasks_read_only()
            .selectable(true)
            .scroll_wide(true)
            .on_link_tx(move |s: &mut H, url: &str, tx: &mut Tx| {
                open_link(s, &drawn, url);
                tx.blur();
            })
            .link_help(|url| Some(url.to_owned()))
            .build(kit(p))
            .key(name)
    };
    let site = mermaid_view::Site { panes: cx.diagrams, home: mermaid_view::Home::Agent, ui: None, k: cx.k, style: style.clone(), space: cx.space, scope: format!("agent-{key}"), width: cx.width };
    match site.flow::<H>(&safe, |range, i| draw(safe[range].to_owned(), format!("agent-{key}-md-{i}"))) {
        Some(runs) => col().key(format!("agent-{key}")).w_full().gap(space::S5).children(runs),
        None => draw(safe.clone(), format!("agent-{key}")),
    }
}

/// A control that is done: `layer2` with the faint words, as a dialog's primary is while it cannot be pressed.
fn done_button(cx: &Ctx, key: &str, label: &str) -> El {
    let c = tokens::colors(cx.k.dark);
    row().key(format!("agent-{key}")).h(space::H_CONTROL).px(space::S5).radius(radius::CONTROL).center().fill(c.layer2).role("button").label(label.to_owned()).disabled(true).child(text(label.to_owned()).font(ty::UI_MED).color(c.faint))
}

fn button<H: AgentPanelHost>(cx: &Ctx, key: &str, label: &str, tone: Tone) -> El {
    if !cx.live {
        return done_button(cx, key, label);
    }
    let b = match tone {
        Tone::Default => buttons::text_button(cx.p, "agent-button", label, false),
        Tone::Primary => buttons::text_button(cx.p, "agent-button", label, true),
        Tone::Danger => buttons::danger_button(cx.p, "agent-button", label),
    };
    let (terminal, seq, sender) = (cx.terminal.to_owned(), cx.seq, key.to_owned());
    buttons::member(b, cx.p).key(format!("agent-{key}")).on_press(move |h: &mut H, _tx: &mut Tx| send(h, &terminal, seq, &sender))
}

/// The Send button of a spec that asks and has no Button of its own: primary, at the end; it does nothing while nothing can be sent (a single Pick with nothing picked and no other field).
fn send_button<H: AgentPanelHost>(cx: &Ctx, spec: &Checked) -> El {
    if !cx.live || cx.form.send_as(spec).is_none() {
        return done_button(cx, "send", "Send");
    }
    let (terminal, seq) = (cx.terminal.to_owned(), cx.seq);
    buttons::member(buttons::text_button(cx.p, "agent-button", "Send", true), cx.p).key(SEND_KEY).on_press(move |h: &mut H, _tx: &mut Tx| send(h, &terminal, seq, SEND_KEY))
}

/// A Pick: its label, then a row for each option (the label and, muted, the detail) with a radio mark, or a check mark with `multiple`. The pointer and Space pick; Enter submits when the spec has no
/// Button.
fn pick<H: AgentPanelHost>(cx: &Ctx, key: &str, label: Option<&str>, options: &[Choice], multiple: bool) -> El {
    let mut rows = col().key(format!("agent-{key}-options")).w_full().gap(space::S1);
    for (i, option) in options.iter().enumerate() {
        let on = cx.form.is_picked(key, &option.value);
        let (terminal, seq, field, value) = (cx.terminal.to_owned(), cx.seq, key.to_owned(), option.value.clone());
        let row_key = format!("agent-{key}-{i}");
        let row = Row { key: row_key, label: &option.label, detail: option.detail.as_deref(), on, multiple, live: cx.live };
        rows = rows.child(pick_row::<H>(cx.p, cx.k.dark, row, move |h: &mut H| toggle(h, &terminal, seq, &field, &value, multiple)));
    }
    let c = tokens::colors(cx.k.dark);
    let mut group = col().key(format!("agent-{key}")).w_full().gap(space::S4);
    if let Some(label) = label {
        group = group.child(text(label.to_owned()).font(ty::UI_MED).color(c.text).wrap().key(format!("agent-{key}-label")));
    }
    let group = group.child(rundr_ui::roving::list(rows, label.unwrap_or("Options")));
    if !(cx.submits && cx.live) {
        return group;
    }
    let (terminal, seq, field) = (cx.terminal.to_owned(), cx.seq, key.to_owned());
    group.on_key(move |h: &mut H, ev: &rune::KeyEvent, tx: &mut Tx| {
        if ev.key != rune::Key::Enter || ev.mods != rune::Mods::default() {
            return false;
        }
        if !tx.key_repeat() {
            send(h, &terminal, seq, &field);
        }
        true
    })
}

/// A press on an option of the showing `seq`: the form takes it (a `multiple` Pick ticks or unticks) while it is that showing's and takes presses.
fn toggle<H: AgentPanelHost>(h: &mut H, terminal: &str, seq: u64, key: &str, value: &str, multiple: bool) {
    let now = h.now_ms();
    if let Some(form) = h.agent_mut().forms.get_mut(terminal).filter(|f| f.seq == seq && f.state.takes(now)) {
        form.pick(key, value, multiple);
    }
}

/// The label and a field: one line, or several with `multiline`; the text sent is `rundr_show::clean_typed`'s of it.
fn input<H: AgentPanelHost>(cx: &Ctx, key: &str, label: &str, placeholder: Option<&str>, multiline: bool) -> El {
    // The field draws the form's own text state: the one its handlers edit. A form that is gone has none (the field is drawn empty).
    let none = rune::TextEdit::default();
    let edit = cx.form.edit_of(key).unwrap_or(&none);
    let (terminal, seq, field) = (cx.terminal.to_owned(), cx.seq, key.to_owned());
    let reach = reaching::<H>(terminal, seq, field);
    // Enter (Ctrl+Enter in several lines) submits only where the spec has no Button of its own.
    let (terminal, field) = (cx.terminal.to_owned(), key.to_owned());
    let submit = move |h: &mut H, _tx: &mut Tx| send(h, &terminal, seq, &field);
    let built = if multiline {
        let mut a = TextArea::new(edit).label(label.to_owned()).spellcheck(false).width(None).auto_grow(3, 8).return_inserts_newline(true).read_only(!cx.live).on_edit(reach);
        if let Some(ph) = placeholder {
            a = a.placeholder(ph.to_owned());
        }
        a = if cx.submits { a.on_submit(submit) } else { a };
        a.build(cx.k)
    } else {
        let mut t = TextInput::new(edit).label(label.to_owned()).spellcheck(false).width(None).read_only(!cx.live).on_edit(reach);
        if let Some(ph) = placeholder {
            t = t.placeholder(ph.to_owned());
        }
        t = if cx.submits { t.on_submit(submit) } else { t };
        t.build(cx.k)
    };
    let c = tokens::colors(cx.k.dark);
    col().key(format!("agent-{key}")).w_full().gap(space::S3).child(text(label.to_owned()).font(ty::UI_MED).color(c.text).wrap().key(format!("agent-{key}-label"))).child(built.key(format!("agent-{key}-field-{seq}")))
}

/// What a field's handler reaches its text through.
fn reaching<H: AgentPanelHost>(terminal: String, seq: u64, key: String) -> impl for<'a> Fn(&'a mut H) -> &'a mut rune::TextEdit + 'static {
    move |h| field_of(h, &terminal, seq, &key)
}

/// The text of the Input `key` for the showing `seq` of `terminal`, where a field's handler reaches it; a showing that was replaced meanwhile has its edits go nowhere.
fn field_of<'a, H: AgentPanelHost>(h: &'a mut H, terminal: &str, seq: u64, key: &str) -> &'a mut rune::TextEdit {
    let page = h.agent_mut();
    match page.forms.get_mut(terminal).filter(|f| f.seq == seq) {
        Some(form) => form.typed(key),
        None => &mut page.stray,
    }
}
