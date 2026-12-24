//! The skills rundr carries: the folders under `skills/` at the repository's root, embedded in the binary, so an agent can be taught them without a file to paste (docs/skills.md).
//! `all` and `find` are the table; `agents` says which agents rundr can teach, how, and which skills folders they read; `install` plans and applies the copy into the skills folders; `cli` is `rundr skill …`; `launch` decides what an agent rundr starts is told; `wire` keeps the folders as the setting says; `launcher` hands the launcher's entry of a source build to the installer (Linux).

pub mod agents;
pub mod cli;
pub mod exe;
pub mod install;
pub mod launch;
pub mod launcher;
pub mod wire;

/// One skill: a `SKILL.md` with a front matter (`name`, `description`) and the instructions after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skill {
    /// The folder's name under `skills/`, and the front matter's `name`.
    pub name: &'static str,
    pub description: &'static str,
    /// The whole file, front matter included, exactly as in the repository.
    pub text: &'static str,
}

/// The one table: a folder under `skills/` is in it or it is not shipped (a test fails on a folder that is missing).
const EMBEDDED: &[(&str, &str)] = &[("show", include_str!("../../../skills/show/SKILL.md"))];

/// The value of `key` in the front matter of `text` (between the first two `---` lines), or none when there is no front matter or no such key.
pub fn front_matter(text: &str, key: &str) -> Option<String> {
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    for line in lines {
        if line.trim_end() == "---" {
            return None;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim() == key
        {
            let v = v.trim();
            return Some(v.trim_matches(['"', '\'']).to_owned()).filter(|v| !v.is_empty());
        }
    }
    None
}

fn parse(name: &'static str, text: &'static str) -> Option<Skill> {
    let described = front_matter(text, "description")?;
    (front_matter(text, "name")? == name).then(|| Skill { name, description: leak(described), text })
}

/// A description lives as long as the process: the table is built once.
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Every skill rundr carries, in the table's order. An entry that does not parse (a test fails on it) is left out.
pub fn all() -> &'static [Skill] {
    static ALL: std::sync::OnceLock<Vec<Skill>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| EMBEDDED.iter().filter_map(|(name, text)| parse(name, text)).collect())
}

/// The skill called `name`.
pub fn find(name: &str) -> Option<Skill> {
    all().iter().find(|s| s.name == name).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A skill that is on disk but not in the table is never shipped: an agent would be taught less than the repository says.
    #[test]
    fn every_folder_under_skills_is_embedded_and_parses() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
        let mut folders: Vec<String> = std::fs::read_dir(&root).unwrap().filter_map(Result::ok).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        folders.sort();
        let mut table: Vec<&str> = EMBEDDED.iter().map(|(n, _)| *n).collect();
        table.sort();
        assert_eq!(folders, table, "skills/ and the EMBEDDED table disagree");
        for (name, text) in EMBEDDED {
            assert_eq!(std::fs::read_to_string(root.join(name).join("SKILL.md")).unwrap(), *text);
            assert!(front_matter(text, "description").is_some(), "{name}: no description in the front matter");
            assert_eq!(front_matter(text, "name").as_deref(), Some(*name), "{name}: the front matter's name is not the folder's");
        }
        assert_eq!(all().len(), EMBEDDED.len(), "a front matter does not parse");
    }

    #[test]
    fn front_matter_reads_only_the_block_at_the_top() {
        assert_eq!(front_matter("---\nname: a\ndescription: \"x: y\"\n---\nname: b\n", "name").as_deref(), Some("a"));
        assert_eq!(front_matter("---\nname: a\ndescription: \"x: y\"\n---\n", "description").as_deref(), Some("x: y"));
        assert_eq!(front_matter("---\ndescription: d\n---\nname: b\n", "name"), None);
        assert_eq!(front_matter("name: a\n", "name"), None);
    }
}
