//! A repository's summary of what was merged: what it was written from, when it is out of date, asking for the ones that are missing, and the file they are kept in.
//!
//! A model is asked only when the person presses the button, once for every repository that needs it (`rundr_explain::generator::digest`).

use crate::model::Read;
use crate::{RepositoriesHost, summing};
use rundr_change::generate::product_words;
use rundr_explain::forge::merged_requests::MergedRequest;
use rundr_explain::generator::digest::{Digest, DigestError, DigestOptions, Repo, digest};
use rundr_explain::generator::llm::{Cancel, Reason};
use rundr_explain::generator::{process_env, tmp_in};
use rundr_explain::{paths::data_home, store};
use rune::Tx;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// Fewer than this need no summary: the title says it.
const WORTH: usize = 2;
const TIMEOUT: Duration = Duration::from_secs(120);

/// `repositories.json`: the summaries, by the repository's common git folder.
pub type Kept = BTreeMap<String, Summary>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub text: String,
    /// The requests it was written from.
    pub of: Vec<u64>,
    /// The model that wrote it.
    pub by: String,
    /// When, in ms.
    pub at: i64,
}

/// What people merged, of what is listed.
pub fn people(read: &Read) -> Vec<&MergedRequest> {
    read.merged.iter().flat_map(|m| &m.requests).filter(|m| !m.bot).collect()
}

/// How many of `people` the summary does not know of.
pub fn behind(summary: &Summary, people: &[&MergedRequest]) -> usize {
    people.iter().filter(|m| !summary.of.contains(&m.number)).count()
}

/// Whether a summary says anything of what is listed now: one of nothing but older requests is not shown.
pub fn speaks(summary: &Summary, people: &[&MergedRequest]) -> bool {
    people.iter().any(|m| summary.of.contains(&m.number))
}

/// Whether the repository should be asked about: enough was merged, and it has no summary or one that misses some.
pub fn due(read: &Read, summary: Option<&Summary>) -> bool {
    let people = people(read);
    people.len() >= WORTH && summary.is_none_or(|s| behind(s, &people) > 0)
}

/// The file's summaries; none where there is no file, or not one that can be read (they can be asked for again).
pub(crate) fn load() -> Kept {
    store::read_json(&rundr_settings::file("repositories.json")).ok().flatten().unwrap_or_default()
}

/// The header's button: asks for what is due, or stops the call that is out.
pub fn pressed<H: RepositoriesHost>(s: &mut H) {
    if s.seams_allowed() {
        return;
    }
    let page = s.repositories();
    let mut asked: Vec<(String, Vec<u64>, Repo)> = Vec::new();
    for place in s.repository_places() {
        let Some(read) = page.read.get(&place.repo).filter(|r| due(r, page.summaries.get(&place.repo))) else { continue };
        if asked.iter().any(|(repo, ..)| *repo == place.repo) {
            continue;
        }
        let people = people(read);
        let merged = people.iter().map(|m| (m.title.clone(), m.author.clone())).collect();
        asked.push((place.repo, people.iter().map(|m| m.number).collect(), Repo { name: place.name, merged }));
    }
    if asked.is_empty() && page.summing == summing::State::Idle {
        return;
    }
    let page = s.repositories_mut();
    match summing::step(&mut page.summing, summing::Event::Pressed) {
        Some(summing::Effect::Ask) => page.cancel = Cancel::new(),
        Some(summing::Effect::Stop) => return page.cancel.cancel(),
        None => return,
    }
    let cancel = page.cancel.clone();
    let settings = s.repositories_facts().settings;
    let (cli, model, explain_env) = (settings.explain_cli.choice(), settings.explain_model.clone(), settings.explain_env.clone());
    s.spawn(
        "rundr-merged-summaries",
        Box::new(move |post| {
            let env = process_env();
            let repos: Vec<Repo> = asked.iter().map(|(.., repo)| repo.clone()).collect();
            let model = Some(model.as_str()).filter(|m| !m.is_empty());
            let said = digest(&DigestOptions { repos: &repos, cli, model, timeout: TIMEOUT, env: &env, explain_env: &explain_env, home: &data_home(), tmp: &tmp_in(&env), cancel: &cancel });
            let asked = asked.into_iter().map(|(repo, of, _)| (repo, of)).collect();
            post(Box::new(move |s: &mut H, _: &mut Tx| ended(s, asked, said)));
        }),
    );
}

/// The call ended: the summaries are shown and kept, or the person is told why there are none. Those that were there stay in either case.
pub fn ended<H: RepositoriesHost>(s: &mut H, asked: Vec<(String, Vec<u64>)>, said: Result<Digest, DigestError>) {
    let at = s.repositories_facts().now;
    let page = s.repositories_mut();
    summing::step(&mut page.summing, summing::Event::Ended);
    let said = match said {
        Ok(said) => said,
        Err(DigestError::Model(error)) if error.reason == Reason::Cancelled => return,
        Err(error) => return s.toast("What was merged could not be summarised", &product_words(&error.to_string()), true),
    };
    for ((repo, of), text) in asked.into_iter().zip(said.texts) {
        if let Some(text) = text {
            page.summaries.insert(repo, Summary { text, of, by: said.by.clone(), at });
        }
    }
    let kept = page.summaries.clone();
    s.spawn(
        "rundr-merged-keep",
        Box::new(move |post| {
            if let Err(error) = store::write_json_atomic(&rundr_settings::file("repositories.json"), &kept) {
                post(Box::new(move |s: &mut H, _: &mut Tx| s.toast("The summaries were not kept", &format!("They are gone when rundr closes: {error}"), true)));
            }
        }),
    );
}
