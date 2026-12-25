//! The app's shared world, the same for every layout: spaces, each with
//! tabs (named pieces of work), each tab holding its terminals and
//! how they're split. Plus which pane has focus and agent attention (done vs
//! seen) with Herdr's rollup. Pure data; the window drives it.

mod moves;

use crate::layout::{Axis, Content, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A named piece of work in a space: its terminals and how they're split.
#[derive(Clone, Debug)]
pub struct Tab {
    pub id: String,
    /// What a person named it, as stored and as the shared layout document has it: never cleaned and never cut. Private to the crate, so that no view reads it; what is drawn is [`Tab::name`].
    pub(crate) name: String,
    /// The arrangement: a row/column tree of terminal blocks. Its id is the tab's.
    pub root: Node,
    pub focused: Option<String>,
    /// Panes focused before, most recent last: closing the focused pane goes back.
    pub before: Vec<String>,
    pub zoomed: Option<String>,
    /// Put away (ms since the epoch): out of the lists, still running. Comes
    /// back when it's shown or one of its agents needs the person.
    pub settled: Option<u64>,
}

/// A place to work, plus the folder its new terminals start in.
#[derive(Clone, Debug)]
pub struct Space {
    pub id: String,
    /// The name someone gave it, as stored and as the shared layout document has it: never cleaned and never cut; empty: named after where its first terminal is (Herdr's way, `Model::space_name`).
    /// Private to the crate, so that no view reads it; what is drawn is [`Space::name`].
    pub(crate) name: String,
    pub folder: String,
    /// The machine its terminals run on (`hc machine ls`); None: this one.
    pub machine: Option<String>,
    pub tabs: Vec<Tab>,
    /// The selected tab.
    pub active: Option<String>,
}

impl Space {
    /// A space on this machine with no name yet (see [`Self::with_stored_name`]).
    pub fn restored(id: &str, folder: &str, tabs: Vec<Tab>, active: Option<String>) -> Space {
        Space { id: id.to_owned(), name: String::new(), folder: folder.to_owned(), machine: None, tabs, active }
    }

    /// What the requests of the spaces are keyed by (`rundr_forge::space_requests::requests`): its id, and a remote machine's space after the machine's name.
    pub fn request_key(&self) -> std::borrow::Cow<'_, str> {
        match &self.machine {
            Some(machine) => format!("{machine}/{}", self.id).into(),
            None => self.id.as_str().into(),
        }
    }

    /// The name as it is stored, for a file that saves it: not safe to draw (that is [`Self::name`]).
    pub fn stored_name(&self) -> &str {
        &self.name
    }

    /// The same, read back from a file: the name is taken as it was stored.
    pub fn with_stored_name(mut self, name: &str) -> Self {
        self.name = name.to_owned();
        self
    }

    /// Its name as it is drawn (see [`Tab::name`]); empty when it has none to show. The one way a view reads a space's name.
    pub fn name(&self) -> String {
        crate::titles::safe(&self.name, crate::titles::ROW)
    }

    /// What the rename field starts with (see [`Tab::field_text`]).
    pub fn field_text(&self) -> String {
        crate::titles::strip(&self.name)
    }

    /// A person renamed it (see [`Tab::rename`]).
    pub fn rename(&mut self, text: &str) {
        let text = text.trim();
        if text != self.name {
            self.name = text.to_owned();
        }
    }
}

/// A closed space, so opening it again doesn't ask for its name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub name: String,
    pub folder: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    /// Needs the person (blocked or error).
    Blocked,
    /// Finished while the person wasn't looking.
    Done,
}

/// What a notification in the system's list was posted for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Posted {
    /// The agent's status: it finished, or is blocked.
    Status,
    /// The agent asks for an answer in the Agent panel.
    Ask,
}

impl Posted {
    /// The id the system's list knows it by: one for each kind, so a finished agent's notice does not replace the urgent one of a question that still waits.
    pub fn id(self, addr: &str) -> String {
        match self {
            Posted::Status => format!("agent-{addr}"),
            Posted::Ask => format!("ask-{addr}"),
        }
    }
}

/// What core and the user's attention say about one terminal.
#[derive(Clone, Debug, Default)]
pub struct Agent {
    /// The program's 7501 word (working, idle, done, blocked, error), if it reports.
    pub word: Option<String>,
    /// The agent's name from its 7501 report (`app`), e.g. "claude-code".
    pub app: Option<String>,
    /// Whether the person has seen it since it last stopped working.
    pub seen: bool,
    /// Bumped on every state change (for "most recent" ordering).
    pub seq: u64,
    /// When the state last changed, ms since the epoch (0: not since the app started).
    pub since: u64,
    /// Whether the system's notification list holds this terminal's status notice, until the person looks or it stops being true (`take_looked_at`, `take_ended`, `take_gone`, `take_all`).
    pub status_posted: bool,
    /// The same for the notice of its ask.
    pub ask_posted: bool,
}

#[derive(Default)]
pub struct Model {
    pub spaces: Vec<Space>,
    /// The selected space.
    pub active: Option<String>,
    pub recent: Vec<Recent>,
    /// Each pane's live folder, for its display name.
    pub pane_folders: BTreeMap<String, String>,
    pub agents: HashMap<String, Agent>,
    seq: u64,
    /// Where each terminal works now: its repo (worktrees included) and branch.
    pub folder_info: HashMap<String, FolderInfo>,
    /// The panes, tabs and spaces that were closed and can be brought back for a while (`closed`).
    pub closed: crate::closed::Closed,
}

/// Herdr's attention priority: blocked > done > working > idle > nothing.
pub fn priority(status: Option<&str>) -> u8 {
    match status {
        Some("blocked") => 4,
        Some("done") => 3,
        Some("working") => 2,
        Some("idle") => 1,
        _ => 0,
    }
}

impl Tab {
    /// A tab as a saved window has it, with no name yet (see [`Self::with_stored_name`]).
    pub fn restored(id: &str, root: Node, focused: Option<String>, zoomed: Option<String>) -> Tab {
        Tab { id: id.to_owned(), name: String::new(), root, focused, before: Vec::new(), zoomed, settled: None }
    }

    /// A tab with one terminal pane.
    pub fn new(id: &str, name: &str, pane_id: &str, address: &str) -> Tab {
        Tab::with_pane(id, name, pane(pane_id, address))
    }

    /// A tab with one pane (a terminal or a mod).
    pub fn with_pane(id: &str, name: &str, pane: Node) -> Tab {
        Tab {
            id: id.to_owned(),
            name: name.to_owned(),
            focused: Some(pane.id.clone()),
            before: Vec::new(),
            root: Node::container(id, Axis::Row, vec![pane]),
            zoomed: None,
            settled: None,
        }
    }

    /// The name as it is stored, for a file that saves it: not safe to draw (that is [`Self::name`]).
    pub fn stored_name(&self) -> &str {
        &self.name
    }

    /// The same, read back from a file: the name is taken as it was stored.
    pub fn with_stored_name(mut self, name: &str) -> Self {
        self.name = name.to_owned();
        self
    }

    /// Its name as it is drawn: without controls, bidi overrides and zero-width characters, at most a row long. Empty when it has none to show. The one way a view reads a tab's name.
    pub fn name(&self) -> String {
        crate::titles::safe(&self.name, crate::titles::ROW)
    }

    /// What the rename field starts with: the name made safe ([`titles::strip`](crate::titles::strip): what a person sees of it, with nothing a name must not hold) and not cut, so a long name is edited whole.
    pub fn field_text(&self) -> String {
        crate::titles::strip(&self.name)
    }

    /// A person (or a script) renamed it: the name becomes the text, as the field held it, trimmed. Text equal to the stored name changes nothing; one that only looks the same as a name that holds
    /// what the safe form hides is a rename (it cleans the name).
    pub fn rename(&mut self, text: &str) {
        let text = text.trim();
        if text != self.name {
            self.name = text.to_owned();
        }
    }

    /// Focuses a pane and remembers the one it leaves.
    pub fn focus(&mut self, pane: &str) {
        if let Some(old) = self.focused.take().filter(|o| o != pane) {
            self.before.retain(|p| *p != old && p != pane);
            self.before.push(old);
            if self.before.len() > 32 {
                self.before.remove(0);
            }
        }
        self.focused = Some(pane.to_owned());
    }

    /// The focused pane, else the first one.
    pub fn focused_pane(&self) -> Option<String> {
        self.focused.clone().filter(|p| self.root.find(p).is_some()).or_else(|| self.root.panes().first().map(|n| n.id.clone()))
    }

    /// The panes that show a terminal, most recently focused first: the focused one, the ones it left (newest first), then the rest in the layout's order.
    pub fn pane_order(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |id: &str| {
            if self.root.find(id).is_some_and(|n| n.terminal().is_some()) && !out.iter().any(|o| o == id) {
                out.push(id.to_owned());
            }
        };
        if let Some(focused) = self.focused_pane() {
            add(&focused);
        }
        for id in self.before.iter().rev() {
            add(id);
        }
        for n in self.root.panes() {
            add(&n.id);
        }
        out
    }

    /// What's drawn: only the zoomed pane when one is zoomed.
    pub fn shown(&self) -> &Node {
        self.zoomed.as_deref().and_then(|z| self.root.find(z)).unwrap_or(&self.root)
    }
}

impl Space {
    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|c| c.id == id)
    }

    /// The selected tab, else the first.
    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.as_deref().and_then(|a| self.tab(a)).or(self.tabs.first())
    }

    fn select(&mut self, ctx: &str) {
        if self.tab(ctx).is_some() {
            self.active = Some(ctx.to_owned());
        }
    }
}

impl Model {
    pub fn fresh_id(&mut self, prefix: &str) -> String {
        use std::hash::{BuildHasher, Hasher};
        let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        format!("{prefix}{:016x}{:016x}", random(), random())
    }

    pub fn fresh_id_on(&mut self, prefix: &str, machine: Option<&str>) -> String {
        crate::mirror::qualify(&self.fresh_id(prefix), machine)
    }

    /// Machine blocks have one order on every screen; order inside each stays shared.
    pub fn order_spaces(&mut self) {
        self.spaces.sort_by(|a, b| a.machine.cmp(&b.machine));
    }

    pub fn active_index(&self) -> Option<usize> {
        let id = self.active.as_deref()?;
        self.spaces.iter().position(|p| p.id == id).or((!self.spaces.is_empty()).then_some(0))
    }

    pub fn active_space(&self) -> Option<&Space> {
        self.active_index().map(|i| &self.spaces[i])
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active_space()?.active_tab()
    }

    pub fn space(&self, id: &str) -> Option<&Space> {
        self.spaces.iter().find(|p| p.id == id)
    }

    pub fn space_mut(&mut self, id: &str) -> Option<&mut Space> {
        self.spaces.iter_mut().find(|p| p.id == id)
    }

    pub fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.spaces.iter().flat_map(|p| p.tabs.iter())
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs().find(|c| c.id == id)
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        self.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find(|c| c.id == id)
    }

    /// The space holding a tab or a node inside one.
    pub fn space_of(&self, node: &str) -> Option<&Space> {
        self.spaces.iter().find(|p| p.tabs.iter().any(|c| c.id == node || c.root.find(node).is_some()))
    }

    /// The tab holding a node (pane, container).
    pub fn tab_of(&self, node: &str) -> Option<&Tab> {
        self.tabs().find(|c| c.root.find(node).is_some())
    }

    fn tab_of_mut(&mut self, node: &str) -> Option<&mut Tab> {
        self.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find(|c| c.root.find(node).is_some())
    }

    /// Adds a space at the end and selects it.
    /// What a space is called: its name, else its first terminal's checkout
    /// (a worktree's own folder; outside git its folder), as Herdr names workspaces.
    pub fn space_name(&self, p: &Space, home: &str) -> String {
        let named = p.name();
        if !named.is_empty() {
            return named;
        }
        let first = p.tabs.iter().flat_map(|c| c.root.terminals()).next();
        let folder = first
            .and_then(|n| n.terminal().and_then(|a| self.folder_info.get(a)).map(|f| f.top.clone()).or_else(|| self.pane_folders.get(&n.id).cloned()))
            .unwrap_or_else(|| p.folder.clone());
        folder_name(&folder, home)
    }

    /// What git said about a space's first terminal's folder.
    pub fn space_info(&self, p: &Space) -> Option<&FolderInfo> {
        p.tabs.iter().flat_map(|c| c.root.terminals()).next().and_then(|n| n.terminal()).and_then(|a| self.folder_info.get(a))
    }

    /// What a tab is called: its name, else its place in its space (1, 2, ...).
    pub fn tab_name(p: &Space, c: &Tab) -> String {
        let named = c.name();
        if !named.is_empty() {
            return named;
        }
        Self::tab_number(p, c).to_string()
    }

    /// A tab's place in its space: 1 for the first.
    pub fn tab_number(p: &Space, c: &Tab) -> usize {
        p.tabs.iter().position(|x| x.id == c.id).unwrap_or(0) + 1
    }

    pub fn add_space(&mut self, id: &str, name: &str, folder: &str, ctx: Tab) {
        let active = Some(ctx.id.clone());
        self.spaces.push(Space { id: id.to_owned(), name: name.to_owned(), folder: folder.to_owned(), machine: None, tabs: vec![ctx], active });
        self.recent.retain(|r| r.name != name);
        self.active = Some(id.to_owned());
    }

    /// Adds a tab after the space's selected one and selects it (not the space).
    pub fn add_tab(&mut self, space: &str, ctx: Tab) -> bool {
        let Some(p) = self.space_mut(space) else { return false };
        let at = p.active.as_deref().and_then(|a| p.tabs.iter().position(|c| c.id == a)).map_or(p.tabs.len(), |i| i + 1);
        let id = ctx.id.clone();
        p.tabs.insert(at, ctx);
        p.active = Some(id);
        true
    }

    /// Splits `target` (a pane) with a new terminal pane and focuses it.
    pub fn split(&mut self, target: &str, axis: Axis, new_pane: &str, address: &str) -> bool {
        self.split_with(target, axis, pane(new_pane, address))
    }

    /// Splits a pane with any block: a terminal, or a mod (a viewer beside the shell).
    pub fn split_with(&mut self, target: &str, axis: Axis, block: Node) -> bool {
        let machine = self.space_of(target).and_then(|s| s.machine.clone());
        let container = self.fresh_id_on("s", machine.as_deref());
        let new_pane = block.id.clone();
        let Some(c) = self.tab_of_mut(target) else { return false };
        if !c.root.split(target, axis, block, container) {
            return false;
        }
        c.zoomed = None;
        c.focus(&new_pane);
        true
    }

    /// Rearranges existing panes in one tab without changing their terminal addresses.
    /// No edge swaps their places; an edge places the source beside the target.
    pub fn move_pane(&mut self, source: &str, target: &str, edge: Option<crate::layout::Edge>) -> bool {
        if source == target {
            return false;
        }
        let Some(tab) = self.tab_of(source) else { return false };
        if !tab.root.find(source).is_some_and(Node::is_pane) || !tab.root.find(target).is_some_and(Node::is_pane) {
            return false;
        }
        let mut root = tab.root.clone();
        if let Some(edge) = edge {
            use crate::layout::Edge;
            let mut pane = root.remove(source).unwrap();
            pane.size = None;
            let axis = if matches!(edge, Edge::Left | Edge::Right) { Axis::Row } else { Axis::Column };
            let machine = self.space_of(source).and_then(|s| s.machine.clone());
            let container = self.fresh_id_on("s", machine.as_deref());
            if !root.split(target, axis, pane, container) {
                return false;
            }
            if matches!(edge, Edge::Left | Edge::Top) {
                root.swap(source, target);
            }
        } else if !root.swap(source, target) {
            return false;
        }
        let tab = self.tab_of_mut(source).unwrap();
        tab.root = root;
        tab.focus(source);
        true
    }

    /// Removes a pane. Returns what else closed: the tab, and the space if it was its last.
    pub fn remove_pane(&mut self, pane_id: &str) -> (bool, bool) {
        let Some(c) = self.tab_of_mut(pane_id) else { return (false, false) };
        c.root.remove(pane_id);
        if c.zoomed.as_deref() == Some(pane_id) {
            c.zoomed = None;
        }
        if !c.root.panes().is_empty() {
            c.before.retain(|p| p != pane_id);
            if c.focused.as_deref() == Some(pane_id) {
                // Back to the pane focused before it that's still here, else the first.
                let here: Vec<String> = c.root.panes().iter().map(|n| n.id.clone()).collect();
                c.before.retain(|p| here.contains(p));
                c.focused = c.before.pop().or_else(|| here.first().cloned());
            }
            return (false, false);
        }
        let id = c.id.clone();
        let (_, space_closed) = self.remove_tab(&id);
        (true, space_closed)
    }

    /// Removes a tab. Returns its terminal addresses and whether its space closed.
    pub fn remove_tab(&mut self, ctx: &str) -> (Vec<String>, bool) {
        let Some(pi) = self.spaces.iter().position(|p| p.tab(ctx).is_some()) else { return (vec![], false) };
        let p = &mut self.spaces[pi];
        let ci = p.tabs.iter().position(|c| c.id == ctx).unwrap();
        let removed = p.tabs.remove(ci);
        if p.active.as_deref() == Some(ctx) {
            // The tab that slides into the slot, or the last one.
            p.active = p.tabs.get(ci).or(p.tabs.last()).map(|c| c.id.clone());
        }
        let closed = p.tabs.is_empty();
        if closed {
            let id = p.id.clone();
            self.remove_space(&id);
        }
        (addresses(&removed.root), closed)
    }

    /// Removes a space (remembered in `recent`). Returns its terminal addresses.
    pub fn remove_space(&mut self, id: &str) -> Vec<String> {
        let Some(pi) = self.spaces.iter().position(|p| p.id == id) else { return vec![] };
        let was_active = self.active_index() == Some(pi);
        let p = self.spaces.remove(pi);
        self.recent.retain(|r| r.name != p.name);
        self.recent.insert(0, Recent { name: p.name.clone(), folder: p.folder.clone() });
        self.recent.truncate(20);
        if was_active {
            self.active = self.spaces.get(pi).or(self.spaces.last()).map(|p| p.id.clone());
        }
        p.tabs.iter().flat_map(|c| addresses(&c.root)).collect()
    }

    /// The focused pane of the selected space's selected tab.
    pub fn focused_pane(&self) -> Option<String> {
        self.active_tab()?.focused_pane()
    }

    /// Selects a tab and its space. Shown again, a settled tab is back.
    pub fn select_tab(&mut self, ctx: &str) -> bool {
        let Some(p) = self.spaces.iter_mut().find(|p| p.tab(ctx).is_some()) else { return false };
        p.select(ctx);
        self.active = Some(p.id.clone());
        self.unsettle(ctx);
        true
    }

    /// Puts a tab away. The shown one hands over to the next unsettled
    /// tab of its space, if there is one.
    pub fn settle(&mut self, ctx: &str, now: u64) -> bool {
        let Some(c) = self.tab_mut(ctx) else { return false };
        c.settled = Some(now);
        let Some(p) = self.spaces.iter_mut().find(|p| p.tab(ctx).is_some()) else { return true };
        if p.active_tab().is_some_and(|c| c.id == ctx) {
            let i = p.tabs.iter().position(|c| c.id == ctx).unwrap_or(0);
            let n = p.tabs.len();
            if let Some(next) = (1..n).map(|k| &p.tabs[(i + k) % n]).find(|c| c.settled.is_none()) {
                p.active = Some(next.id.clone());
            }
        }
        true
    }

    pub fn unsettle(&mut self, ctx: &str) -> bool {
        self.tab_mut(ctx).is_some_and(|c| c.settled.take().is_some())
    }

    /// Focuses a pane anywhere: selects its space and tab.
    pub fn focus_pane(&mut self, pane_id: &str) -> bool {
        let Some(c) = self.tab_of_mut(pane_id) else { return false };
        c.focus(pane_id);
        let ctx = c.id.clone();
        self.select_tab(&ctx)
    }

    /// The address shown in a pane block.
    pub fn address_of(&self, pane_id: &str) -> Option<String> {
        self.tabs().find_map(|c| c.root.find(pane_id)).and_then(|n| n.terminal()).map(str::to_owned)
    }

    pub fn pane_of(&self, address: &str) -> Option<String> {
        self.tabs().flat_map(|c| c.root.terminals()).find(|n| n.terminal() == Some(address)).map(|n| n.id.clone())
    }

    /// Focuses the pane that shows the terminal `address`, if one does (`focus_pane`).
    pub fn focus_pane_of(&mut self, address: &str) -> bool {
        self.pane_of(address).is_some_and(|pane| self.focus_pane(&pane))
    }

    /// Every terminal in every tab, in space → tab → pane order.
    pub fn all_addresses(&self) -> Vec<String> {
        self.tabs().flat_map(|c| addresses(&c.root)).collect()
    }

    /// Which terminals the person is looking at: the selected tab's.
    pub fn visible_addresses(&self) -> Vec<String> {
        self.active_tab().map(|c| addresses(c.shown())).unwrap_or_default()
    }

    /// Applies a status word from core (Herdr's seen rules).
    pub fn set_word(&mut self, address: &str, word: Option<String>, app: Option<String>, looking: bool) -> bool {
        let a = self.agents.entry(address.to_owned()).or_insert_with(|| Agent { seen: true, ..Default::default() });
        a.app = app.or(a.app.take());
        if a.word == word {
            return false;
        }
        let was_busy = matches!(a.word.as_deref(), Some("working" | "blocked"));
        match word.as_deref() {
            Some("working" | "blocked") => a.seen = true,
            // A finish you didn't watch is "done" until you look at it.
            Some(_) if was_busy => a.seen = looking,
            _ => {}
        }
        a.word = word;
        self.seq += 1;
        a.seq = self.seq;
        a.since = now_ms();
        true
    }

    /// Herdr's attention rule for a change of 7501 word: needing you always
    /// alerts; finishing alerts only if the person wasn't looking.
    pub fn alert(prev: Option<&str>, new: Option<&str>, looking: bool) -> Option<Alert> {
        let blocked = |w: Option<&str>| matches!(w, Some("blocked" | "error"));
        let busy = |w: Option<&str>| matches!(w, Some("working" | "blocked" | "error"));
        if blocked(new) && !blocked(prev) {
            Some(Alert::Blocked)
        } else if busy(prev) && new.is_some() && !busy(new) && !looking {
            Some(Alert::Done)
        } else {
            None
        }
    }

    /// `alert` for one terminal: only ours ring. A sub-agent reports to its
    /// parent; a terminal in none of the spaces (another machine's, another
    /// app's) isn't the person's business here.
    pub fn alert_for(&self, addr: &str, sub_agent: bool, prev: Option<&str>, new: Option<&str>, looking: bool) -> Option<Alert> {
        if sub_agent || self.pane_of(addr).is_none() {
            return None;
        }
        Self::alert(prev, new, looking)
    }

    /// Marks what the person is looking at as seen.
    pub fn mark_seen(&mut self, addresses: &[String]) -> bool {
        let mut changed = false;
        for addr in addresses {
            if let Some(a) = self.agents.get_mut(addr)
                && !a.seen
            {
                a.seen = true;
                changed = true;
            }
        }
        changed
    }

    /// Records that the system's notification list holds one of kind `what` for `addr` (posted with `what.id(addr)`).
    pub fn note_posted(&mut self, addr: &str, what: Posted) {
        let a = self.agents.entry(addr.to_owned()).or_insert_with(|| Agent { seen: true, ..Default::default() });
        match what {
            Posted::Status => a.status_posted = true,
            Posted::Ask => a.ask_posted = true,
        }
    }

    /// The ids of the notices the person has come to, forgotten here (the caller takes them off the list): a status notice for every terminal among `looking`, and an ask's for the one whose Agent panel
    /// content is in view (`in_panel`): looking at a terminal is not reading its question.
    pub fn take_looked_at(&mut self, looking: &[String], in_panel: Option<&str>) -> Vec<String> {
        let mut taken = Vec::new();
        for (addr, a) in &mut self.agents {
            if a.status_posted && looking.contains(addr) {
                a.status_posted = false;
                taken.push(Posted::Status.id(addr));
            }
            if a.ask_posted && in_panel == Some(addr.as_str()) {
                a.ask_posted = false;
                taken.push(Posted::Ask.id(addr));
            }
        }
        taken.sort();
        taken
    }

    /// Whether a change of word from `prev` to `new` is an agent that needed the person going on by itself (or ending).
    pub fn unblocked(prev: Option<&str>, new: Option<&str>) -> bool {
        let blocked = |w: Option<&str>| matches!(w, Some("blocked" | "error"));
        blocked(prev) && !blocked(new)
    }

    /// The id of `addr`'s status notice, forgotten here, if the list holds one: what it said (needs you) is not true any more.
    pub fn take_ended(&mut self, addr: &str) -> Option<String> {
        let a = self.agents.get_mut(addr).filter(|a| a.status_posted)?;
        a.status_posted = false;
        Some(Posted::Status.id(addr))
    }

    /// The id of `addr`'s ask notice, forgotten here, if the list holds one: its showing was answered, cleared, replaced or ended.
    pub fn take_ask(&mut self, addr: &str) -> Option<String> {
        let a = self.agents.get_mut(addr).filter(|a| a.ask_posted)?;
        a.ask_posted = false;
        Some(Posted::Ask.id(addr))
    }

    /// The ids of every notice of a terminal that `live` does not hold any more, forgotten here. The entry itself stays: the saved window and a pane whose end is still being checked read it,
    /// and a listing that misses a terminal for one turn must not make it new (it would ring again).
    pub fn take_gone(&mut self, live: impl Fn(&str) -> bool) -> Vec<String> {
        let mut gone: Vec<&str> = self.agents.iter().filter(|(addr, a)| (a.status_posted || a.ask_posted) && !live(addr)).map(|(addr, _)| addr.as_str()).collect();
        gone.sort_unstable();
        let gone: Vec<String> = gone.into_iter().map(str::to_owned).collect();
        gone.iter().flat_map(|addr| [self.take_ended(addr), self.take_ask(addr)]).flatten().collect()
    }

    /// The ids of every notice the list holds, forgotten here: the window is closing.
    pub fn take_all(&mut self) -> Vec<String> {
        self.take_gone(|_| false)
    }

    /// What the UI shows: working, blocked, done (finished, unseen), idle, or None (not an agent).
    pub fn status(&self, address: &str) -> Option<&'static str> {
        let a = self.agents.get(address)?;
        Some(match a.word.as_deref()? {
            "working" => "working",
            "blocked" | "error" => "blocked",
            _ if !a.seen => "done",
            _ => "idle",
        })
    }

    /// When something in a tab last changed state, ms (None: nothing since the app started).
    pub fn changed_at(&self, c: &Tab) -> Option<u64> {
        addresses(&c.root).iter().filter_map(|a| self.agents.get(a)).map(|a| a.since).filter(|t| *t > 0).max()
    }

    /// Since when an agent in a tab has been working, ms (the earliest, if several).
    pub fn working_since(&self, c: &Tab) -> Option<u64> {
        addresses(&c.root)
            .iter()
            .filter_map(|a| self.agents.get(a))
            .filter(|a| a.word.as_deref() == Some("working") && a.since > 0)
            .map(|a| a.since)
            .min()
    }

    /// The most urgent status among some terminals.
    pub fn rollup<'a>(&self, addresses: impl IntoIterator<Item = &'a String>) -> Option<&'static str> {
        addresses.into_iter().filter_map(|a| self.status(a)).max_by_key(|s| priority(Some(s)))
    }
}

pub fn pane(id: &str, address: &str) -> Node {
    Node::block(id, Content::Terminal { terminal: address.to_owned() })
}

/// A folder as a name: its last part, `~` for the home folder (`/` and `\` both).
pub fn folder_name(path: &str, home: &str) -> String {
    let full = path;
    let path = path.trim_end_matches(['/', '\\']);
    let home = home.trim_end_matches(['/', '\\']);
    let same = if cfg!(windows) { path.eq_ignore_ascii_case(home) } else { path == home };
    if full.is_empty() || same {
        return "~".into();
    }
    if path.is_empty() {
        return full[..1].to_owned();
    }
    path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path).to_owned()
}

/// Terminal addresses in a subtree, in tree order.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// How long ago, in the words the sidebar, the tab cards and the Changes view use: `<1m`, `5m`, `3h`, `2d`.
pub fn duration(ms: u64) -> String {
    let m = ms / 60_000;
    if m < 1 {
        return "<1m".into();
    }
    if m < 60 {
        return format!("{m}m");
    }
    let h = m / 60;
    if h < 24 { format!("{h}h") } else { format!("{}d", h / 24) }
}

pub fn addresses(node: &Node) -> Vec<String> {
    node.terminals().iter().filter_map(|n| n.terminal().map(str::to_owned)).collect()
}

/// What git says about a terminal's folder: its checkout, branch and distance from upstream, and the repository it
/// belongs to (spaces in one repository nest under their main checkout in the sidebar).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderInfo {
    /// The checkout's top folder (a worktree's own), else the folder itself.
    pub top: String,
    pub branch: Option<String>,
    /// The commit HEAD is at (`# branch.oid` of the status); empty on a branch with no commit yet. A move of it is a commit, a checkout or a pull.
    pub head: String,
    /// Commits ahead of and behind the upstream branch (0 without one).
    pub ahead: u32,
    pub behind: u32,
    /// The repository's common git directory: what every checkout of one repository shares. Empty when the folder is not
    /// in a repository (or git could not say).
    pub repo: String,
    /// The checkout's own git directory (a linked worktree's lies inside the repository's).
    pub git_dir: String,
    /// The repository's name: the folder that holds its `.git`, else the bare directory without `.git`.
    pub name: String,
    /// A linked worktree rather than the repository's own checkout.
    pub linked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A notification leaves the system's list when what it says stops being true or the person comes to what it was about, and only that one: another terminal's stays, looking at a terminal is not
    /// reading its question (only the Agent panel's content in view is), and a status and an ask of one terminal are two notices.
    #[test]
    fn a_notification_goes_when_it_is_answered_or_not_true_any_more_and_no_other_does() {
        let mut m = model_with_one();
        for t in ["t1", "t2"] {
            m.note_posted(t, Posted::Status);
        }
        m.note_posted("t3", Posted::Ask);
        m.note_posted("t2", Posted::Ask);
        assert_ne!(Posted::Status.id("t2"), Posted::Ask.id("t2"));
        assert_eq!(m.take_looked_at(&["t1".into()], None), ["agent-t1"]);
        assert!(m.take_looked_at(&["t1".into()], None).is_empty(), "taken once");
        assert!(m.take_looked_at(&["t2".into(), "t3".into()], None) == ["agent-t2"], "looking at a terminal leaves its ask");
        assert!(m.take_looked_at(&[], Some("t1")).is_empty(), "a status is not an answer to the panel");
        assert_eq!(m.take_looked_at(&[], Some("t3")), ["ask-t3"]);
        assert_eq!(m.take_looked_at(&[], Some("t2")), ["ask-t2"]);
    }

    /// An agent that goes on by itself takes its own status notice with it and no other's; a terminal that ends takes both kinds; closing takes all that are left.
    #[test]
    fn a_status_notice_ends_with_the_block_and_every_notice_with_its_terminal_or_the_window() {
        assert!(Model::unblocked(Some("blocked"), Some("working")) && Model::unblocked(Some("error"), Some("idle")) && Model::unblocked(Some("blocked"), None));
        assert!(!Model::unblocked(Some("blocked"), Some("error")) && !Model::unblocked(Some("working"), Some("idle")) && !Model::unblocked(None, Some("working")));
        let mut m = model_with_one();
        for t in ["t1", "t2", "t3"] {
            m.note_posted(t, Posted::Status);
        }
        m.note_posted("t3", Posted::Ask);
        assert_eq!(m.take_ended("t1").as_deref(), Some("agent-t1"));
        assert_eq!(m.take_ended("t1"), None, "taken once");
        assert_eq!(m.take_ask("t2"), None, "t2 posted no ask");
        assert_eq!(m.take_gone(|a| a != "t3"), ["agent-t3", "ask-t3"]);
        assert!(m.take_gone(|a| a != "t3").is_empty());
        m.note_posted("t3", Posted::Ask);
        assert_eq!(m.take_all(), ["agent-t2", "ask-t3"]);
        assert!(m.take_all().is_empty());
    }

    /// A name a person gave is stored whole: a long folder's name is not cut with an ellipsis (the shared document and the recent list would hold the cut one), and the recent entry of it is removed.
    #[test]
    fn a_space_and_a_tab_keep_the_name_they_were_given() {
        let long = format!("{}\u{200d}\u{1f4bb}  x", "folder".repeat(40));
        let mut m = Model { recent: vec![Recent { name: long.clone(), folder: "/f".into() }, Recent { name: "other".into(), folder: "/o".into() }], ..Default::default() };
        m.add_space("s", &long, "/f", Tab::new("t", &long, "p", "t1"));
        assert_eq!((m.spaces[0].name.as_str(), m.spaces[0].tabs[0].name.as_str()), (long.as_str(), long.as_str()));
        assert_eq!(m.recent.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["other"]);
        // Drawn it is cut; stored it is not.
        assert_eq!(m.spaces[0].name().chars().count(), crate::titles::ROW);
        // The rename field holds the name whole and safe, and what it holds is what a rename stores.
        let field = m.spaces[0].field_text();
        assert_eq!(field.chars().count(), long.chars().count() - 1, "the double space is one, nothing is cut");
        m.spaces[0].rename(&field);
        assert_eq!(m.spaces[0].name, field);
        m.spaces[0].rename("  \u{1f469}\u{200d}\u{1f4bb} ");
        assert_eq!(m.spaces[0].name, "\u{1f469}\u{200d}\u{1f4bb}");
    }

    /// Fixing one letter of a long name keeps the other 119 (the field was the name cut at 80 with an ellipsis, and what was typed was stored), and a rename whose text only looks like the name is a rename.
    #[test]
    fn fixing_one_letter_of_a_long_name_keeps_the_rest() {
        let long: String = (0..120).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        let mut m = Model::default();
        m.add_space("s", &long, "/f", Tab::new("t", &long, "p", "t1"));
        let fixed = long.replacen('a', "A", 1);
        assert_eq!(m.spaces[0].field_text(), long, "a long name is in the field whole");
        assert_eq!(m.spaces[0].tabs[0].field_text(), long);
        m.spaces[0].rename(&fixed);
        m.spaces[0].tabs[0].rename(&fixed);
        assert_eq!((m.spaces[0].name.as_str(), m.spaces[0].tabs[0].name.as_str()), (fixed.as_str(), fixed.as_str()));
        assert_eq!(m.spaces[0].name.chars().count(), 120);
        // A name that holds a hidden character, renamed to what it looks like.
        let mut hidden = Model::default();
        hidden.add_space("s", "ab\u{200b}c", "/f", Tab::new("t", "ab\u{200b}c", "p", "t1"));
        hidden.spaces[0].rename("abc");
        hidden.spaces[0].tabs[0].rename("abc");
        assert_eq!((hidden.spaces[0].name.as_str(), hidden.spaces[0].tabs[0].name.as_str()), ("abc", "abc"));
    }

    #[test]
    fn durations_read_short() {
        assert_eq!([duration(30_000), duration(5 * 60_000), duration(3 * 3_600_000), duration(49 * 3_600_000)], ["<1m", "5m", "3h", "2d"]);
    }

    #[test]
    fn folders_name_as_in_herdr_on_every_system() {
        assert_eq!(folder_name("/home/can", "/home/can"), "~");
        assert_eq!(folder_name("/home/can/", "/home/can"), "~");
        assert_eq!(folder_name("/Users/can/Projects/herdr", "/Users/can"), "herdr");
        assert_eq!(folder_name("/", "/home/can"), "/");
        assert_eq!(folder_name("", "/home/can"), "~");
        assert_eq!(folder_name(r"C:\Users\can\src\api", r"C:\Users\can"), "api");
        assert_eq!(folder_name(r"\\?\C:\Users\can\src\api\", r"C:\Users\can"), "api");
        assert_eq!(folder_name("C:/Users/can/src/web", r"C:\Users\can"), "web");
    }

    #[test]
    fn alerts_follow_herdr() {
        let alert = Model::alert;
        assert_eq!(alert(Some("working"), Some("blocked"), true), Some(Alert::Blocked));
        assert_eq!(alert(Some("blocked"), Some("error"), false), None);
        assert_eq!(alert(Some("working"), Some("idle"), false), Some(Alert::Done));
        assert_eq!(alert(Some("blocked"), Some("done"), false), Some(Alert::Done));
        assert_eq!(alert(Some("working"), Some("idle"), true), None);
        assert_eq!(alert(None, Some("idle"), false), None);
        assert_eq!(alert(Some("working"), None, false), None);
    }

    #[test]
    fn only_our_own_agents_alert() {
        let m = model_with_one();
        // In a space: it rings.
        assert_eq!(m.alert_for("t1", false, Some("working"), Some("done"), false), Some(Alert::Done));
        // Another machine's, or another app's, in none of the spaces: quiet.
        assert_eq!(m.alert_for("vps/t7", false, Some("working"), Some("done"), false), None);
        assert_eq!(m.alert_for("t9", false, Some("working"), Some("blocked"), false), None);
        // A sub-agent reports to its parent, not to the person.
        assert_eq!(m.alert_for("t1", true, Some("working"), Some("blocked"), false), None);
    }

    fn model_with_one() -> Model {
        let mut m = Model::default();
        m.add_space("p1", "api", "/src/api", Tab::new("c1", "fix login", "x1", "t1"));
        m
    }

    #[test]
    fn closing_the_last_pane_closes_tab_then_space_and_remembers_it() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "docs", "x2", "t2"));
        m.add_space("p2", "web", "/src/web", Tab::new("c3", "deploy", "x3", "t3"));
        assert_eq!(m.active.as_deref(), Some("p2"));
        assert_eq!(m.remove_pane("x3"), (true, true));
        assert_eq!(m.active.as_deref(), Some("p1"));
        assert_eq!(m.recent, [Recent { name: "web".into(), folder: "/src/web".into() }]);
        // A tab closes with its last pane; the space stays while it has another.
        assert_eq!(m.remove_pane("x2"), (true, false));
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c1"));
        // Opening it again takes it off the recent list.
        m.add_space("p4", "web", "/src/web", Tab::new("c4", "x", "x4", "t4"));
        assert!(m.recent.is_empty());
    }

    #[test]
    fn a_mod_is_a_pane_beside_terminals() {
        let mut m = model_with_one();
        let viewer = Node::block("x2", Content::Mod { name: "markdown".into(), props: json!({ "file": "README.md" }) });
        assert!(m.split_with("x1", Axis::Row, viewer));
        let c = m.tab("c1").unwrap();
        assert_eq!(c.root.panes().len(), 2);
        assert_eq!(c.focused.as_deref(), Some("x2"));
        // It has no terminal: nothing to restart or kill, and the tab survives
        // its terminal pane closing.
        assert_eq!(m.address_of("x2"), None);
        assert_eq!(m.remove_pane("x1"), (false, false));
        assert_eq!(m.tab("c1").unwrap().root.panes().len(), 1);
    }

    #[test]
    fn pane_moves_preserve_terminals_and_focus_for_swap_and_every_edge() {
        use crate::layout::Edge;
        for edge in [None, Some(Edge::Left), Some(Edge::Right), Some(Edge::Top), Some(Edge::Bottom)] {
            let mut m = model_with_one();
            m.split("x1", Axis::Row, "x2", "t2");
            m.split("x2", Axis::Column, "x3", "t3");
            assert!(m.move_pane("x1", "x3", edge));
            assert_eq!(m.focused_pane().as_deref(), Some("x1"));
            for (pane, address) in [("x1", "t1"), ("x2", "t2"), ("x3", "t3")] {
                assert_eq!(m.address_of(pane).as_deref(), Some(address));
            }
            let root = &m.active_tab().unwrap().root;
            assert_eq!(root.panes().len(), 3);
            if let Some(edge) = edge {
                let parent = root.parent_of("x1").unwrap();
                let expected_axis = if matches!(edge, Edge::Left | Edge::Right) { Axis::Row } else { Axis::Column };
                assert_eq!(parent.axis(), Some(expected_axis));
                let ids: Vec<_> = parent.children().iter().map(|n| n.id.as_str()).collect();
                let source = ids.iter().position(|id| *id == "x1").unwrap();
                let target = ids.iter().position(|id| *id == "x3").unwrap();
                assert_eq!(source < target, matches!(edge, Edge::Left | Edge::Top));
                assert_eq!(source.abs_diff(target), 1);
            }
        }
    }

    #[test]
    fn invalid_pane_moves_leave_the_model_alone() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "docs", "x2", "t2"));
        let before = format!("{:?}", m.spaces);
        for (source, target) in [("x1", "x1"), ("x1", "missing"), ("missing", "x1"), ("x1", "x2"), ("c1", "x1")] {
            assert!(!m.move_pane(source, target, None));
            assert_eq!(format!("{:?}", m.spaces), before);
        }
    }

    #[test]
    fn finishes_you_did_not_watch_are_done_until_seen() {
        let mut m = model_with_one();
        m.set_word("t1", Some("working".into()), Some("claude".into()), false);
        assert_eq!(m.status("t1"), Some("working"));
        m.set_word("t1", Some("idle".into()), None, false);
        assert_eq!(m.status("t1"), Some("done"));
        assert_eq!(m.rollup(&m.all_addresses()), Some("done"));
        m.mark_seen(&["t1".into()]);
        assert_eq!(m.status("t1"), Some("idle"));
        // Watching it finish: straight to idle.
        m.set_word("t1", Some("working".into()), None, true);
        m.set_word("t1", Some("done".into()), None, true);
        assert_eq!(m.status("t1"), Some("idle"));
        m.set_word("t1", Some("blocked".into()), None, true);
        assert_eq!(m.rollup(&m.all_addresses()), Some("blocked"));
    }

}
