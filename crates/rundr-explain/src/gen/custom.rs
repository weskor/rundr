//! Custom providers: the providers the user defined in their own omp configuration, whose credential is whatever they configured there (a helper
//! command, a token, a key). omp 19.1.0 (its own documentation, `docs/models.md`, and the program):
//!
//! - **Where they are defined.** `models.yml` in the agent directory, or `models.yaml` where there is no `models.yml`. The root key `providers` maps a
//!   provider id to its entry. An entry with a non-empty `models` list is a full custom provider (`baseUrl`, `api` and, unless `auth: none` or
//!   `auth: oauth`, an `apiKey` are then required); an entry without one only overrides a built-in provider (a base URL, headers, a key).
//! - **How a credential is declared.** `apiKey` is an environment variable's name (the literal text when the variable is unset), or, starting with
//!   `!`, a shell command (`/bin/sh -c`, run in the working directory, 10 seconds) whose trimmed stdout is the key. `headers` values can start with `!`
//!   too. The command runs when a request needs the key, in omp's own environment and with omp's `HOME`.
//! - **Order of credentials.** `--api-key`, the `models.yml` `apiKey` of the provider, a stored OAuth login, a stored API key from `omp login`, a
//!   registered fallback, the provider's environment variable, any other stored key.
//!
//! rundr calls a provider custom when its id is defined there with its own models. Only the ids are read from the file (never an `apiKey` or a header,
//! which are the user's own and may be a literal secret): nothing of it is kept, logged or put in an error.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The files omp reads its provider definitions from, in its order of precedence.
pub const FILES: [&str; 2] = ["models.yml", "models.yaml"];

/// A configuration this large is not read.
const MAX_BYTES: u64 = 1024 * 1024;

/// The file omp would read provider definitions from in `agent_dir`: `models.yml`, else `models.yaml`.
pub fn config_file(agent_dir: &Path) -> Option<PathBuf> {
    FILES.iter().map(|name| agent_dir.join(name)).find(|path| fs::metadata(path).is_ok_and(|meta| meta.is_file()))
}

/// The ids of the providers `agent_dir`'s configuration defines with their own models, in file order. `Ok` and empty where there is no file.
/// `Err` says why the file cannot be read, never what it holds.
pub fn defined_in(agent_dir: &Path) -> Result<Vec<String>, String> {
    let Some(path) = config_file(agent_dir) else { return Ok(Vec::new()) };
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut text = String::new();
    let read = fs::File::open(&path).and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut text));
    if let Err(err) = read {
        return Err(format!("{name} could not be read ({})", err.kind()));
    }
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("{name} is larger than 1 MiB"));
    }
    defined_providers(&text).map_err(|why| format!("{name}: {why}"))
}

/// The provider ids of `text` (the contents of a `models.yml`) that define their own models. Reads block-style YAML (what omp writes and its
/// documentation shows) and JSON; any other way of writing the `providers` mapping is an `Err` naming the construct.
pub fn defined_providers(text: &str) -> Result<Vec<String>, String> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        return from_json(trimmed);
    }
    from_block_yaml(text)
}

fn usable_id(id: &str) -> bool {
    super::omp::is_selector(&format!("{id}/x")) && !id.contains('/')
}

fn from_json(text: &str) -> Result<Vec<String>, String> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Err("it is written in flow style, which only JSON is read in".to_string());
    };
    let Some(Value::Object(providers)) = root.get("providers") else { return Ok(Vec::new()) };
    Ok(providers
        .iter()
        .filter(|(id, entry)| usable_id(id) && entry.get("models").and_then(Value::as_array).is_some_and(|models| !models.is_empty()))
        .map(|(id, _)| id.clone())
        .collect())
}

/// One meaningful line: its indentation and what follows it, with the comment cut.
struct Line<'a> {
    indent: usize,
    text: &'a str,
    /// Where the next line begins (so the file's bytes up to the end of this line, its end of line included, are `..next`).
    next: usize,
}

/// `text` without a trailing comment (a `#` at the start or after a space, outside quotes) and without trailing blanks.
fn without_comment(text: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut previous = ' ';
    for (at, c) in text.char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if (c == '"' || c == '\'') && previous.is_whitespace() => quote = Some(c),
            None if c == '#' && previous.is_whitespace() => return text[..at].trim_end(),
            None => {}
        }
        previous = c;
    }
    text.trim_end()
}

fn lines(text: &str) -> Result<Vec<Line<'_>>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    for full in text.split_inclusive('\n') {
        let next = at + full.len();
        at = next;
        let raw = full.strip_suffix('\n').map_or(full, |line| line.strip_suffix('\r').unwrap_or(line));
        let body = raw.trim_start_matches(' ');
        if body.starts_with('\t') {
            return Err("it is indented with a tab".to_string());
        }
        let text = without_comment(body);
        if text.is_empty() || text == "---" || text == "..." || text.starts_with('%') {
            continue;
        }
        out.push(Line { indent: raw.len() - body.len(), text, next });
    }
    Ok(out)
}

/// `key: rest` of a block mapping line: the key (a quoted one unquoted) and what follows the colon.
fn split_key(text: &str) -> Option<(String, &str)> {
    if let Some(quote) = text.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = &text[1..];
        let end = inner.find(quote)?;
        let rest = inner[end + 1..].strip_prefix(':')?;
        return Some((inner[..end].to_string(), rest.trim()));
    }
    let at = text.find(':')?;
    let (key, rest) = (&text[..at], &text[at + 1..]);
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    Some((key.trim().to_string(), rest.trim()))
}

/// One entry of the `providers` mapping written as a block: its id and its lines (the ones under the `id:` line).
struct Entry<'a> {
    id: String,
    lines: Vec<&'a Line<'a>>,
}

/// The `providers` mapping of a block-style file.
struct Providers<'a> {
    /// The indentation of the entries (two spaces where the mapping is empty).
    level: usize,
    entries: Vec<Entry<'a>>,
    /// Where a new entry goes: the end of the last line of the mapping (the end of the `providers:` line where it has no entry).
    insert_at: usize,
}

/// The `providers` mapping of block-style `lines`; `Ok(None)` where the file has none (or an empty flow one, `{}`).
fn block_providers<'a>(lines: &'a [Line<'a>]) -> Result<Option<Providers<'a>>, String> {
    let Some(start) = lines.iter().position(|l| l.indent == 0 && split_key(l.text).is_some_and(|(key, _)| key == "providers")) else {
        return Ok(None);
    };
    let rest = split_key(lines[start].text).map_or("", |(_, rest)| rest);
    if !rest.is_empty() {
        return if matches!(rest, "~" | "null" | "{}") { Ok(None) } else { Err("`providers` is not written as a block mapping".to_string()) };
    }
    let body: Vec<&Line<'_>> = lines[start + 1..].iter().take_while(|l| l.indent > 0).collect();
    let Some(first) = body.first() else { return Ok(Some(Providers { level: 2, entries: Vec::new(), insert_at: lines[start].next })) };
    let level = first.indent;
    let mut entries = Vec::new();
    let mut at = 0;
    while at < body.len() {
        let line = body[at];
        if line.indent != level {
            return Err("its `providers` entries are not at one indentation".to_string());
        }
        let Some((id, rest)) = split_key(line.text) else { return Err("`providers` holds a line that is not `id:`".to_string()) };
        let end = body[at + 1..].iter().position(|l| l.indent <= level).map_or(body.len(), |n| at + 1 + n);
        let entry = body[at + 1..end].to_vec();
        at = end;
        if !rest.is_empty() {
            if matches!(rest, "~" | "null") {
                continue;
            }
            return Err(format!("provider {id} is not written as a block mapping"));
        }
        entries.push(Entry { id, lines: entry });
    }
    let insert_at = body.last().map_or(lines[start].next, |last| last.next);
    Ok(Some(Providers { level, entries, insert_at }))
}

fn from_block_yaml(text: &str) -> Result<Vec<String>, String> {
    let lines = lines(text)?;
    let Some(providers) = block_providers(&lines)? else { return Ok(Vec::new()) };
    let mut found = Vec::new();
    for entry in providers.entries {
        if usable_id(&entry.id) && has_models(&entry.lines)? {
            found.push(entry.id);
        }
    }
    Ok(found)
}

/// Whether a provider's block has a `models` key with at least one model.
fn has_models(entry: &[&Line<'_>]) -> Result<bool, String> {
    let Some(first) = entry.first() else { return Ok(false) };
    for (n, line) in entry.iter().enumerate().filter(|(_, l)| l.indent == first.indent) {
        let Some((key, rest)) = split_key(line.text) else { continue };
        if key != "models" {
            continue;
        }
        return Ok(match rest {
            "" => entry.get(n + 1).is_some_and(|next| next.indent > line.indent || (next.indent == line.indent && next.text.starts_with("- "))),
            "~" | "null" | "[]" => false,
            _ if rest.starts_with('[') => true,
            _ => return Err("`models` is not written as a list".to_string()),
        });
    }
    Ok(false)
}

// ---- what the configuration says about a provider's API and compat (read for the tools-off check; never a key, a header or any other value) ----

/// The `api` omp's request goes through where it reports the tools it declared (omp 19.1.0, with [`ModelFacts::mid_conversation_tool_changes`]).
pub const REPORTING_API: &str = "anthropic-messages";

/// What the configuration says about one model of a provider, the provider's own settings being the model's defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFacts {
    pub id: String,
    /// omp's `api` for the model: its own, else its provider's. `None` where the file writes neither, or writes it in a way that is not read.
    pub api: Option<String>,
    /// `compat.supportsMidConversationToolChanges`: with an `anthropic-messages` api, what makes omp 19.1.0 report a request's tools.
    pub mid_conversation_tool_changes: bool,
}

/// The models of `provider` with the settings the tools-off check cares about; empty where the file does not define it as a block (or JSON) or
/// cannot be read.
pub fn models_of(text: &str, provider: &str) -> Vec<ModelFacts> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') { json_models(trimmed, provider) } else { yaml_models(text, provider).unwrap_or_default() }
}

/// Whether omp reports the tools of a request to `provider`'s models: every one of them is an `anthropic-messages` model that sets
/// `compat.supportsMidConversationToolChanges` (omp 19.1.0's rule, read off the file; a run asks omp itself).
pub fn reports_tools(models: &[ModelFacts]) -> bool {
    !models.is_empty() && models.iter().all(|m| m.api.as_deref() == Some(REPORTING_API) && m.mid_conversation_tool_changes)
}

fn scalar(rest: &str) -> String {
    rest.trim().trim_matches('"').trim_matches('\'').to_string()
}

const FLAG: &str = "supportsMidConversationToolChanges";

/// The flag as a line of a block says it: `supportsMidConversationToolChanges: true`.
fn flag_of(lines: &[&Line<'_>]) -> Option<bool> {
    lines.iter().filter_map(|l| split_key(l.text)).find(|(key, _)| key == FLAG).map(|(_, value)| scalar(value).eq_ignore_ascii_case("true"))
}

fn yaml_models(text: &str, provider: &str) -> Result<Vec<ModelFacts>, String> {
    let lines = lines(text)?;
    let Some(providers) = block_providers(&lines)? else { return Ok(Vec::new()) };
    let Some(entry) = providers.entries.iter().find(|e| e.id == provider) else { return Ok(Vec::new()) };
    let Some(level) = entry.lines.first().map(|l| l.indent) else { return Ok(Vec::new()) };
    let at_level = |key: &str| entry.lines.iter().position(|l| l.indent == level && split_key(l.text).is_some_and(|(k, _)| k == key));
    let api = entry.lines.iter().filter(|l| l.indent == level).filter_map(|l| split_key(l.text)).find(|(key, _)| key == "api").map(|(_, v)| scalar(v)).filter(|v| !v.is_empty());
    let nested = |at: usize, base: usize| -> Vec<&Line<'_>> { entry.lines[at + 1..].iter().copied().take_while(|l| l.indent > base).collect() };
    let provider_flag = at_level("compat").and_then(|at| flag_of(&nested(at, level)));
    let Some(models_at) = at_level("models") else { return Ok(Vec::new()) };
    let region: Vec<&Line<'_>> = entry.lines[models_at + 1..].iter().copied().take_while(|l| l.indent > level || (l.indent == level && is_item(l.text))).collect();
    let Some(dash) = region.iter().find(|l| is_item(l.text)).map(|l| l.indent) else { return Ok(Vec::new()) };
    let mut items: Vec<Vec<&Line<'_>>> = Vec::new();
    for line in region {
        if line.indent == dash && is_item(line.text) {
            items.push(Vec::new());
        }
        if let Some(item) = items.last_mut() {
            item.push(line);
        }
    }
    let mut models = Vec::new();
    for item in items {
        let first = item[0];
        let inner = first.text[1..].trim_start();
        let keys = first.indent + (first.text.len() - inner.len());
        let mut pairs: Vec<(String, String)> = split_key(inner).map(|(k, v)| (k, scalar(v))).into_iter().collect();
        pairs.extend(item[1..].iter().filter(|l| l.indent == keys).filter_map(|l| split_key(l.text)).map(|(k, v)| (k, scalar(v))));
        let Some(id) = pairs.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone()).filter(|v| !v.is_empty()) else { continue };
        let own_api = pairs.iter().find(|(k, _)| k == "api").map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
        let own_flag = flag_of(&item);
        models.push(ModelFacts { id, api: own_api.or_else(|| api.clone()), mid_conversation_tool_changes: own_flag.or(provider_flag).unwrap_or(false) });
    }
    Ok(models)
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

fn json_models(text: &str, provider: &str) -> Vec<ModelFacts> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let Some(entry) = root.get("providers").and_then(|p| p.get(provider)) else { return Vec::new() };
    let flag = |value: &Value| value.get("compat").and_then(|c| c.get(FLAG)).and_then(Value::as_bool);
    let api = entry.get("api").and_then(Value::as_str);
    let provider_flag = flag(entry);
    let Some(Value::Array(models)) = entry.get("models") else { return Vec::new() };
    models
        .iter()
        .filter_map(|model| {
            let id = model.get("id").and_then(Value::as_str)?;
            Some(ModelFacts {
                id: id.to_string(),
                api: model.get("api").and_then(Value::as_str).or(api).map(str::to_string),
                mid_conversation_tool_changes: flag(model).or(provider_flag).unwrap_or(false),
            })
        })
        .collect()
}

// ---- the configuration file as it is, and the probe's copy of it ----

/// A configuration file as it was read once: its text, and what identifies it (size, modification time and a hash of its bytes), so a probe's result
/// is remembered for this file only.
pub struct ConfigFile {
    pub path: PathBuf,
    /// The file's bytes, which are UTF-8 text (anything else is refused).
    pub text: String,
    size: u64,
    mtime: i64,
    mtime_nsec: i64,
    sha1: String,
}

impl ConfigFile {
    /// Reads `path`. `Err` says why it cannot be used, never what it holds.
    pub fn read(path: &Path) -> Result<ConfigFile, String> {
        use sha1::{Digest, Sha1};
        use std::os::unix::fs::MetadataExt;
        let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let mut file = fs::File::open(path).map_err(|err| format!("{name} could not be read ({})", err.kind()))?;
        let meta = file.metadata().map_err(|err| format!("{name} could not be read ({})", err.kind()))?;
        let mut bytes = Vec::new();
        file.by_ref().take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|err| format!("{name} could not be read ({})", err.kind()))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("{name} is larger than 1 MiB"));
        }
        let sha1 = Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let text = String::from_utf8(bytes).map_err(|_| format!("{name} is not UTF-8 text"))?;
        Ok(ConfigFile { path: path.to_path_buf(), text, size: meta.len(), mtime: meta.mtime(), mtime_nsec: meta.mtime_nsec(), sha1 })
    }

    /// `size:mtime.nanoseconds:sha1`: what a remembered probe holds for.
    pub fn fingerprint(&self) -> String {
        format!("{}:{}.{}:{}", self.size, self.mtime, self.mtime_nsec, self.sha1)
    }
}

/// The provider the probe's copy of the configuration adds.
pub struct Loopback<'a> {
    /// `http://127.0.0.1:<port>` (and `/v1` for the OpenAI shapes): see [`super::loopback::Shape::base_url`].
    pub base_url: &'a str,
    /// omp's `api` value of the local endpoint's shape.
    pub api: &'a str,
    /// The model's name: the real model's, so omp's own rules for that name apply to the probe as to the run.
    pub model: &'a str,
}

/// The text of the configuration the probe runs with: `text` byte for byte, with the provider [`super::loopback::PROVIDER`] added at the end of its
/// `providers` mapping (a block mapping, or a JSON object). Nothing of `text` is parsed for a value or changed; the one thing added is a block of
/// lines (or one JSON member) at a line boundary (before the `}` that closes `providers`). `Err` says why it cannot be done, never what the file holds.
pub fn with_loopback(text: &str, lb: &Loopback<'_>) -> Result<String, String> {
    use super::loopback::{DUMMY_KEY, PROVIDER};
    if text.contains(PROVIDER) {
        return Err(format!("it already mentions {PROVIDER}"));
    }
    let before = defined_providers(text)?;
    let trimmed = text.trim_start();
    let out = if trimmed.starts_with('{') {
        let Some((close, empty)) = json_providers_end(text) else { return Err("its `providers` is not a JSON object of providers".to_string()) };
        let member = serde_json::json!({
            "baseUrl": lb.base_url, "api": lb.api, "apiKey": DUMMY_KEY,
            "models": [{ "id": lb.model, "name": "rundr loopback probe", "reasoning": false, "input": ["text"], "contextWindow": 100_000, "maxTokens": 4096 }],
        });
        let comma = if empty { "" } else { "," };
        format!("{}{comma}{}: {member}{}", &text[..close], serde_json::to_string(PROVIDER).unwrap_or_default(), &text[close..])
    } else {
        let lines = lines(text)?;
        let Some(providers) = block_providers(&lines)? else { return Err("it has no `providers` mapping written as a block (a flow mapping such as `providers: {}` cannot be added to)".to_string()) };
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let (i1, i2, i3, i4) = (" ".repeat(providers.level), " ".repeat(providers.level + 2), " ".repeat(providers.level + 4), " ".repeat(providers.level + 6));
        let model = serde_json::to_string(lb.model).unwrap_or_default();
        let rows = [
            format!("{i1}# Added by rundr for its tools-off check; it is not in your own file."),
            format!("{i1}{PROVIDER}:"),
            format!("{i2}baseUrl: {}", lb.base_url),
            format!("{i2}api: {}", lb.api),
            format!("{i2}apiKey: {DUMMY_KEY}"),
            format!("{i2}models:"),
            format!("{i3}- id: {model}"),
            format!("{i4}name: rundr loopback probe"),
            format!("{i4}reasoning: false"),
            format!("{i4}input: [text]"),
            format!("{i4}contextWindow: 100000"),
            format!("{i4}maxTokens: 4096"),
        ];
        let added: String = rows.iter().map(|row| format!("{row}{eol}")).collect();
        let (head, tail) = text.split_at(providers.insert_at);
        let separator = if head.is_empty() || head.ends_with('\n') { "" } else { eol };
        format!("{head}{separator}{added}{tail}")
    };
    let after = defined_providers(&out).map_err(|why| format!("the copy with the local provider does not read back ({why})"))?;
    if !before.iter().all(|id| after.contains(id)) || !after.iter().any(|id| id == PROVIDER) {
        return Err("the copy with the local provider does not read back as the file's providers plus one".to_string());
    }
    Ok(out)
}

/// In the text of a JSON object: where the `}` that closes the object under the root key `providers` is, and whether that object is empty.
fn json_providers_end(text: &str) -> Option<(usize, bool)> {
    fn string_end(bytes: &[u8], mut at: usize) -> Option<usize> {
        at += 1;
        while at < bytes.len() {
            match bytes[at] {
                b'\\' => at += 2,
                b'"' => return Some(at + 1),
                _ => at += 1,
            }
        }
        None
    }
    let bytes = text.as_bytes();
    let skip = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    };
    let (mut depth, mut at, mut key_next) = (0usize, 0usize, false);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                let end = string_end(bytes, at)?;
                if depth == 1 && key_next {
                    key_next = false;
                    let colon = skip(end);
                    if &text[at + 1..end - 1] == "providers" && bytes.get(colon) == Some(&b':') {
                        let open = skip(colon + 1);
                        if bytes.get(open) != Some(&b'{') {
                            return None;
                        }
                        let (mut nested, mut k) = (0usize, open);
                        while k < bytes.len() {
                            match bytes[k] {
                                b'"' => {
                                    k = string_end(bytes, k)?;
                                    continue;
                                }
                                b'{' | b'[' => nested += 1,
                                b'}' | b']' => {
                                    nested -= 1;
                                    if nested == 0 {
                                        return Some((k, text[open + 1..k].trim().is_empty()));
                                    }
                                }
                                _ => {}
                            }
                            k += 1;
                        }
                        return None;
                    }
                }
                at = end;
                continue;
            }
            b'{' | b'[' => {
                depth += 1;
                key_next = depth == 1 && bytes[at] == b'{';
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            b',' => key_next = depth == 1,
            _ => {}
        }
        at += 1;
    }
    None
}
