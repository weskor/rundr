//! What the engine decides about a claim's agent, and what it keeps of a claim request's token: pure rules, held to a table.

use super::*;

fn agent(words: &[&str]) -> Here {
    Here::Agent { app: words[0].to_owned(), words: words.iter().map(|w| (*w).to_owned()).collect() }
}

/// What a case says: what is, the kept reading, the profile, what the terminal holds now, and what the engine does.
type Case = (&'static str, Option<&'static str>, Option<&'static str>, Here, Agent);

#[test]
fn a_claim_is_ended_for_another_agent_only_when_like_is_compared_with_like() {
    let table: [Case; 10] = [
        ("the same agent", Some("claude"), Some("claude-t1"), agent(&["claude"]), Agent::Same),
        ("a record that gained program.key after the claim", Some("claude-code"), Some("claude-code-t1"), agent(&["claude", "claude-code"]), Agent::Same),
        ("another agent in the terminal", Some("claude"), Some("claude-t1"), agent(&["codex"]), Agent::Gone),
        ("a shell where an agent was", Some("claude"), Some("claude-t1"), Here::Person, Agent::Gone),
        ("--as foo-t1 in t1, another agent now: the name was the caller's", None, Some("foo-t1"), agent(&["codex"]), Agent::Same),
        ("--as foo, a shell now: it may have been claimed from that shell", None, Some("foo"), Here::Person, Agent::Same),
        ("no reading at the claim, from an unknown terminal, a shell now: the agent left before it was read", None, Some("agent-t1"), Here::Person, Agent::Gone),
        ("no reading at the claim, from an unknown terminal: the first one is adopted", None, Some("agent-t1"), agent(&["claude", "claude-code"]), Agent::Adopt("claude claude-code".to_owned())),
        ("no record of the terminal now", Some("claude"), Some("claude-t1"), Here::Unknown, Agent::Same),
        ("no reading and a name that is not the engine's", None, None, agent(&["codex"]), Agent::Same),
    ];
    for (what, kept, profile, now, want) in table {
        assert_eq!(agent_check(kept, profile, "t1", &now), want, "{what}");
    }
}

#[test]
fn a_token_is_kept_for_a_retry_whatever_number_of_claims_came_after_it_and_forgotten_by_age_oldest_first() {
    let tmp = rundr_testkit::tmp::Tmp::new("service-board-tokens");
    let mut k = Keeper::open(tmp.path(), 0, HOLDER_SILENCE).expect("a board");
    let first = k.token(Some("r-0"), 0).unwrap();
    for n in 1..=1_100 {
        k.token(Some(&format!("r-{n}")), 1_000 + n).unwrap();
    }
    assert_eq!(k.token(Some("r-0"), 5_000).unwrap(), first, "a retry after 1,100 other claims is answered with the same token");
    assert!(k.tokens.len() > 1_100, "nothing is dropped all at once");
    let later = TOKENS_KEPT_FOR + 2_000;
    assert_ne!(k.token(Some("r-0"), later).unwrap(), first, "older than a retry's time: forgotten");
    assert!(k.tokens.contains_key("r-1100"), "the newer ones stay");
    drop(k);
}
