//! The coding agents rundr knows how to start.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    /// Claude Code (`claude`).
    #[default]
    Claude,
    /// oh-my-pi (`omp`).
    Omp,
}

impl Agent {
    pub fn parse(s: &str) -> Option<Agent> {
        match s {
            "claude" => Some(Agent::Claude),
            "omp" => Some(Agent::Omp),
            _ => None,
        }
    }

    /// The program on PATH; both take their first message as the last argument and stay interactive.
    pub fn program(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Omp => "omp",
        }
    }
}
