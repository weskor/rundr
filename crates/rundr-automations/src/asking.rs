//! What a script asks a person in the middle of a run (`ui.pick`, `ui.input`): the question as data, how a script's arguments become one, and what an answer may be.
//!
//! The engine holds each question while its run waits ([`crate::engine::Engine`]: one table, a deadline each), writes it to `live.json` for every window to show, and takes the first answer that
//! arrives by the request-id rule of every command ([`crate::once`]); the host gives the answer to the worker that is blocked in the script. Time spent waiting is not the script's: see
//! [`crate::script`]. Only a run a person started may ask ([`crate::run::Starter`]).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::Ms;
use crate::text::clean;
use crate::time::MINUTE;

/// How long a question waits for a person when the script does not say: then the run fails "nobody answered".
pub const DEFAULT_WAIT: Ms = 10 * MINUTE;
/// The longest a script may make it wait.
pub const LONGEST_WAIT: Ms = 60 * MINUTE;
/// The most choices a pick offers, and the longest text an input takes.
pub const ITEMS_MAX: usize = 200;
pub const TEXT_MAX: usize = 32 << 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Form {
    /// Choose from a list: one, or several (`many`).
    Pick { items: Vec<Item>, many: bool },
    /// Type a line, starting from `value`.
    Input { value: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub title: String,
    pub placeholder: String,
    pub form: Form,
    /// How long it waits for a person, in milliseconds.
    pub wait: Ms,
}

/// A question that waits, as `live.json` carries it to the windows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub id: String,
    pub workspace: String,
    pub automation: String,
    pub name: String,
    pub since: Ms,
    pub deadline: Ms,
    pub prompt: Prompt,
}

fn text_of(args: &Value, key: &str, max: usize) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(|s| clean(s, max)).filter(|s| !s.is_empty())
}

impl Prompt {
    /// The question a script's arguments describe: `ui.pick({ title, placeholder, items: [{ id, title, subtitle? }], many?, timeout? })` or `ui.input({ title, placeholder, value?, timeout? })`.
    pub fn from_args(kind: &str, args: &Value) -> Result<Prompt, String> {
        let title = text_of(args, "title", 200).ok_or_else(|| format!("ui.{kind} needs a title"))?;
        let placeholder = text_of(args, "placeholder", 200).unwrap_or_default();
        let wait = match args.get("timeout") {
            None | Some(Value::Null) => DEFAULT_WAIT,
            Some(t) => t.as_f64().filter(|s| *s >= 1.0 && *s <= (LONGEST_WAIT / 1000) as f64).map(|s| (s * 1000.0) as Ms).ok_or_else(|| format!("ui.{kind}: timeout is a number of seconds, 1 to {}", LONGEST_WAIT / 1000))?,
        };
        let form = match kind {
            "pick" => {
                let list = args.get("items").and_then(Value::as_array).ok_or("ui.pick needs items: [{ id, title }]")?;
                if list.is_empty() || list.len() > ITEMS_MAX {
                    return Err(format!("ui.pick needs between 1 and {ITEMS_MAX} items"));
                }
                let mut items: Vec<Item> = Vec::new();
                for entry in list {
                    let id = entry.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 200).ok_or("every item of ui.pick needs an id (a short string)")?;
                    if items.iter().any(|i| i.id == id) {
                        return Err(format!("ui.pick: two items have the id {id:?}"));
                    }
                    let title = text_of(entry, "title", 200).ok_or_else(|| format!("the item {id:?} of ui.pick needs a title"))?;
                    items.push(Item { id: id.to_owned(), title, subtitle: text_of(entry, "subtitle", 200) });
                }
                Form::Pick { items, many: args.get("many").and_then(Value::as_bool).unwrap_or(false) }
            }
            _ => Form::Input { value: args.get("value").and_then(Value::as_str).map(|s| clean(s, 1000)).unwrap_or_default() },
        };
        Ok(Prompt { title, placeholder, form, wait })
    }

    /// What the script gets for a person's answer (`None`: Esc, the script gets `null`), or why the answer is not one of this question's: a window cannot make a script believe in a choice that was not offered.
    pub fn accept(&self, answer: Option<&Value>) -> Result<Value, String> {
        let Some(answer) = answer.filter(|a| !a.is_null()) else { return Ok(Value::Null) };
        match (&self.form, answer) {
            (Form::Pick { items, many: false }, Value::String(id)) if items.iter().any(|i| &i.id == id) => Ok(answer.clone()),
            (Form::Pick { items, many: true }, Value::Array(ids)) if ids.iter().all(|id| id.as_str().is_some_and(|id| items.iter().any(|i| i.id == id))) => Ok(json!(ids)),
            (Form::Input { .. }, Value::String(text)) if text.len() <= TEXT_MAX => Ok(json!(crate::text::clean_block(text, TEXT_MAX, false))),
            (Form::Pick { .. }, _) => Err("that is not one of the choices offered".to_owned()),
            (Form::Input { .. }, _) => Err("that is not a line of text".to_owned()),
        }
    }
}

/// What a script is told when no one answered in time.
pub fn nobody(wait: Ms) -> String {
    if wait >= MINUTE { format!("nobody answered within {} minutes", wait / MINUTE) } else { format!("nobody answered within {} seconds", wait / 1000) }
}
