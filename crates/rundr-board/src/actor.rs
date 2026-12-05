//! Who writes. The crate trusts the actor it is given: the transport says who calls.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActorKind {
    Person,
    Agent,
    Engine,
}

/// `{ id, name, kind }`. A person is `local:user:<login>`, an agent is a profile of that person, `local:user:<login>+<profile>`, and the engine's own writes are `rundr:engine`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    pub id: String,
    pub name: String,
    pub kind: ActorKind,
    /// The herdr terminal an agent runs in (`HC_TERMINAL_ID`); the transport fills it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

pub const ENGINE_ID: &str = "rundr:engine";

impl Actor {
    pub fn person(login: &str) -> Actor {
        Actor { id: format!("local:user:{}", login.to_lowercase()), name: login.to_owned(), kind: ActorKind::Person, terminal: None }
    }

    /// A profile of the person: `claude via julian`.
    pub fn agent(login: &str, profile: &str, terminal: Option<String>) -> Actor {
        Actor { id: format!("local:user:{}+{}", login.to_lowercase(), profile.to_lowercase()), name: format!("{profile} via {login}"), kind: ActorKind::Agent, terminal }
    }

    pub fn engine() -> Actor {
        Actor { id: ENGINE_ID.to_owned(), name: "rundr".to_owned(), kind: ActorKind::Engine, terminal: None }
    }

    /// The person behind the actor: the id before the `+`.
    pub fn person_id(&self) -> &str {
        self.id.split('+').next().unwrap_or(&self.id)
    }

    /// The profile of an agent, as the id says it.
    pub fn profile(&self) -> Option<&str> {
        self.id.split_once('+').map(|(_, p)| p)
    }

    /// The agent an id names, `<person>+<profile>` (the id of `Actor::agent`), or none when `id` is not one: assignment carries whole ids.
    pub fn from_id(id: &str) -> Option<Actor> {
        let (person, profile) = id.split_once('+')?;
        if person.is_empty() || profile.is_empty() || id.chars().any(char::is_whitespace) || profile.contains('+') {
            return None;
        }
        let login = person.rsplit(':').next().filter(|l| !l.is_empty())?;
        Some(Actor { id: id.to_lowercase(), name: format!("{profile} via {login}"), kind: ActorKind::Agent, terminal: None })
    }

    /// Whether `self` may do what the owner of a task does: a profile owns only the tasks it made; a person, as themselves, any of their profiles' and, as the one person on this machine, the
    /// tasks the engine made (the place of the reference's `manage`).
    pub fn acts_as(&self, owner: &Actor) -> bool {
        self.id == owner.id || (self.kind == ActorKind::Person && (self.id == owner.person_id() || owner.kind == ActorKind::Engine))
    }
}
