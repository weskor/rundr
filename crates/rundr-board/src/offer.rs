//! Whose text may instruct whom. A task's text is instructions for whoever claims it, so `claim --ready` offers an agent only the tasks whose text it may follow; a task by id is a deliberate act
//! on one task and asks nothing of this. The same rule as Vercel Board's (`--ready` takes only your own until you name whose you take), with one addition: a task a person let through.
//!
//! An instruction is two acts: someone wrote the text (the author of the root message) and someone made it a task (the owner). Both count.

use crate::actor::Actor;

/// Whether the task `owner` made of `author`'s text may instruct `actor` through `claim --ready`, with the ids `--from` named:
/// 1. a person let it through (`let_through`) and `--from` names that person's id: the person's own act reaches every agent that takes their word;
/// 2. otherwise both the owner and the author are ones `actor` trusts: `actor` itself, or an id `--from` names by its whole id (`local:user:wes` is what wes made and wrote himself, not what his
///    agents did; `local:user:wes+claude-t1` is that agent's).
///
/// An assignment is no part of it: it orders and narrows what is offered, and never widens it. A task that still waits for the person is offered to nobody (`Task::awaits_person`).
pub(crate) fn instructs(actor: &Actor, owner: &Actor, author: &Actor, let_through: bool, from: &[String]) -> bool {
    let trusts = |who: &Actor| who.id == actor.id || from.contains(&who.id);
    (let_through && from.iter().any(|f| f == owner.person_id())) || (trusts(owner) && trusts(author))
}
