//! `request_details` against a real forge, read-only: `cargo run -p rundr-explain --example request_details -- <origin url> <number>`.
//! Prints what the Change view's Overview would show of the request: its title, state, people, the first 200 characters of its description and its
//! checks with their statuses. Runs `gh pr view` (or `glab mr view`, one GraphQL query and, where that is refused, two GETs) in a scratch folder;
//! nothing is created or changed on the forge.

use rundr_explain::change::parse_origin;
use rundr_explain::forge;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(url), Some(number)) = (args.next(), args.next().and_then(|n| n.parse::<u64>().ok())) else {
        eprintln!("usage: request_details <origin url> <number>");
        std::process::exit(2);
    };
    let Some(origin) = parse_origin(&url) else {
        eprintln!("{url} is not a GitHub or GitLab address");
        std::process::exit(2);
    };
    let scratch = std::env::temp_dir();
    match forge::details_of(&scratch, &origin, number, forge::TIMEOUT) {
        Ok(d) => {
            println!("title:       {}", d.title);
            println!("number:      {} ({:?}, {})", d.number, d.forge, d.host);
            println!("state:       {:?}, draft {}, conflicts {}, mergeable {:?}", d.state, d.draft, d.conflicts, d.mergeable);
            println!("author:      {}", d.author);
            println!("branches:    {} -> {}", d.source_branch, d.target_branch);
            println!("head:        {}", d.head_sha.as_deref().unwrap_or("-"));
            println!("created:     {:?}  updated: {:?} (unix seconds)", d.created_at, d.updated_at);
            println!("labels:      {:?}", d.labels);
            println!("reviewers:   {:?}", d.reviewers.iter().map(|r| format!("{} ({})", r.login, r.state.word())).collect::<Vec<_>>());
            println!("url:         {} (openable: {})", d.url, d.openable_url().is_some());
            let first: String = d.description.chars().take(200).collect();
            println!("description: {} bytes{}; first 200 characters:\n---\n{first}\n---", d.description.len(), if d.description_cut { " (cut)" } else { "" });
            println!("checks:      {} ({}){}", d.checks.len(), d.counts().line(), if d.checks_more { ", more than listed" } else { "" });
            for c in &d.checks {
                let took = c.duration.map_or(String::new(), |t| format!(" {}s", t.as_secs()));
                println!("  [{:9}] {} / {}{took}  {}", c.status.word(), c.group.as_deref().unwrap_or("-"), c.name, c.link().unwrap_or("-"));
            }
        }
        Err(error) => {
            eprintln!("error: {error} ({error:?})");
            std::process::exit(1);
        }
    }
}
