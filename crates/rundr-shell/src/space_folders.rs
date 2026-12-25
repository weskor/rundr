//! The folders a person sorts the sidebar's spaces into (one level, each on one machine) and what the list shows of them: which rows there are when folders and checkouts are folded, and what a
//! folded one has to say for the rows it hides ([`lines`], [`urgent`]). The app's own (`ui.json`), never part of the layout the core syncs. Which space comes before which is still the
//! model's order: a folder only says which spaces are together.

use crate::spaces::{Item, Placed};
use serde::{Deserialize, Serialize};

/// A folder: its name, its machine (`None`: this computer) and the spaces in it. A checkout is in it with its worktrees.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    #[serde(default)]
    pub spaces: Vec<String>,
}

/// The folders, in the order the list shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Folders(Vec<Folder>);

impl Folders {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Folder> {
        self.0.iter().find(|f| f.id == id)
    }

    /// The folders of one machine, in order.
    pub fn on<'a>(&'a self, machine: Option<&'a str>) -> impl Iterator<Item = &'a Folder> {
        self.0.iter().filter(move |f| f.machine.as_deref() == machine)
    }

    /// The folder `space` is in.
    pub fn of(&self, space: &str) -> Option<&Folder> {
        self.0.iter().find(|f| f.spaces.iter().any(|s| s == space))
    }

    /// Where the folder of `space` is among the folders, counted from 1; 0 for a space in none (`Item::folder`).
    pub fn place(&self, space: &str) -> usize {
        self.0.iter().position(|f| f.spaces.iter().any(|s| s == space)).map_or(0, |i| i + 1)
    }

    /// `name` as a folder may be called: not empty, and not what another folder (`but` aside) of the machine is called.
    fn named(&self, name: &str, machine: Option<&str>, but: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a folder needs a name".into());
        }
        if self.on(machine).any(|f| f.id != but && f.name.eq_ignore_ascii_case(name)) {
            return Err(format!("there is already a folder called {name}"));
        }
        Ok(name.to_owned())
    }

    /// Makes an empty folder, the last of its machine, and says its id.
    pub fn create(&mut self, name: &str, machine: Option<&str>) -> Result<String, String> {
        let name = self.named(name, machine, "")?;
        let last = self.0.iter().filter_map(|f| f.id.strip_prefix('f')?.parse::<u64>().ok()).max().unwrap_or(0);
        let id = format!("f{}", last + 1);
        self.0.push(Folder { id: id.clone(), name, machine: machine.map(str::to_owned), spaces: Vec::new() });
        Ok(id)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let machine = self.get(id).ok_or_else(|| format!("no folder {id:?}"))?.machine.clone();
        let name = self.named(name, machine.as_deref(), id)?;
        self.0.iter_mut().filter(|f| f.id == id).for_each(|f| f.name.clone_from(&name));
        Ok(())
    }

    /// Takes the folder away; its spaces stay, in no folder.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let at = self.0.iter().position(|f| f.id == id).ok_or_else(|| format!("no folder {id:?}"))?;
        self.0.remove(at);
        Ok(())
    }

    /// Puts `spaces` (a checkout and its worktrees), which are on `machine`, in `folder`, or in none.
    pub fn put(&mut self, spaces: &[String], machine: Option<&str>, folder: Option<&str>) -> Result<(), String> {
        if let Some(id) = folder {
            let to = self.get(id).ok_or_else(|| format!("no folder {id:?}"))?;
            if to.machine.as_deref() != machine {
                return Err("a folder holds the spaces of one machine".into());
            }
        }
        for f in &mut self.0 {
            f.spaces.retain(|s| !spaces.contains(s));
            if Some(f.id.as_str()) == folder {
                f.spaces.extend_from_slice(spaces);
            }
        }
        Ok(())
    }

    /// Moves a folder before or after `target`, a folder of the same machine.
    pub fn relocate(&mut self, id: &str, target: &str, before: bool) -> Result<(), String> {
        let find = |id: &str| self.0.iter().position(|f| f.id == id).ok_or_else(|| format!("no folder {id:?}"));
        let (from, to) = (find(id)?, find(target)?);
        if from == to || self.0[from].machine != self.0[to].machine {
            return Err("a folder moves among the folders of its machine".into());
        }
        let folder = self.0.remove(from);
        let to = to - usize::from(from < to) + usize::from(!before);
        self.0.insert(to, folder);
        Ok(())
    }

    /// The folder one place up or down from `id` on its machine.
    pub fn beside(&self, id: &str, up: bool) -> Option<&Folder> {
        let peers: Vec<&Folder> = self.on(self.get(id)?.machine.as_deref()).collect();
        let me = peers.iter().position(|f| f.id == id)?;
        peers.get(if up { me.checked_sub(1)? } else { me + 1 }).copied()
    }

    /// Forgets the spaces `here` does not know any more.
    pub fn keep(&mut self, here: impl Fn(&String) -> bool) {
        self.0.iter_mut().for_each(|f| f.spaces.retain(&here));
    }
}

/// What `ui.json`'s `folded` calls a folded folder, and a checkout whose worktrees are folded away.
pub fn folder_key(id: &str) -> String {
    format!("folder:{id}")
}

pub fn trees_key(space: &str) -> String {
    format!("space:{space}")
}

/// A row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A folder's head: how many checkouts are in it, and the items its fold hides.
    Folder { id: String, name: String, count: usize, folded: bool, hidden: Vec<usize> },
    /// A space: how many worktrees it can fold away (0: it has no fold), and the items its fold hides.
    Space { row: Placed, trees: usize, folded: bool, hidden: Vec<usize> },
}

/// The rows of one machine's list. `rows` is what `spaces::ordered` says (those in no folder first, then folder by folder), `ids` the spaces' ids by item. A fold never hides the `active`
/// space: its row stays, a worktree's under its checkout's.
pub fn lines(items: &[Item], rows: &[Placed], ids: &[&str], folders: &Folders, machine: Option<&str>, folded: &[String], active: Option<&str>) -> Vec<Line> {
    let is_folded = |key: String| folded.contains(&key);
    let shown = |r: &Placed| active == Some(ids[r.item]);
    let blocks: Vec<&[Placed]> = rows.chunk_by(|_, next| next.tree).collect();
    let block = |b: &[Placed], out: &mut Vec<Line>| {
        let trees = b.len() - 1;
        let folded = trees > 0 && is_folded(trees_key(ids[b[0].item]));
        let (kept, hidden): (Vec<Placed>, Vec<Placed>) = b[1..].iter().partition(|r| !folded || shown(r));
        out.push(Line::Space { row: b[0], trees, folded, hidden: hidden.iter().map(|r| r.item).collect() });
        out.extend(kept.into_iter().map(|row| Line::Space { row, trees: 0, folded: false, hidden: Vec::new() }));
    };
    let of = |b: &&&[Placed], n: usize| items[b[0].item].folder == n;
    let mut out = Vec::new();
    blocks.iter().filter(|b| of(b, 0)).for_each(|b| block(b, &mut out));
    for (n, f) in folders.0.iter().enumerate().filter(|(_, f)| f.machine.as_deref() == machine) {
        let mine: Vec<&&[Placed]> = blocks.iter().filter(|b| of(b, n + 1)).collect();
        let folded = is_folded(folder_key(&f.id));
        let head = out.len();
        out.push(Line::Folder { id: f.id.clone(), name: f.name.clone(), count: mine.len(), folded, hidden: Vec::new() });
        if !folded {
            mine.iter().for_each(|b| block(b, &mut out));
            continue;
        }
        let mut under = Vec::new();
        for b in mine {
            let here = b.iter().any(shown);
            for (i, row) in b.iter().enumerate() {
                if here && (i == 0 || shown(row)) {
                    out.push(Line::Space { row: *row, trees: 0, folded: false, hidden: Vec::new() });
                } else {
                    under.push(row.item);
                }
            }
        }
        if let Line::Folder { hidden, .. } = &mut out[head] {
            *hidden = under;
        }
    }
    out
}

/// The word a fold says for the rows it hides: the most urgent of theirs. Someone waiting for the person comes first, then what failed, what is done and what is working.
pub fn urgent<'a>(words: impl IntoIterator<Item = &'a str>) -> &'a str {
    const ORDER: [&str; 4] = ["blocked", "failed", "done", "working"];
    words.into_iter().filter_map(|w| Some((ORDER.iter().position(|o| *o == w)?, w))).min().map_or("", |(_, w)| w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_core::model::FolderInfo;
    use crate::spaces::ordered;

    const IDS: [&str; 6] = ["a", "a1", "a2", "b", "c", "vps/x"];

    fn list(folders: &Folders, folded: &[&str], active: &str) -> Vec<String> {
        let git = |linked| FolderInfo { repo: "/a/.git".into(), linked, ..Default::default() };
        let infos = [Some(git(false)), Some(git(true)), Some(git(true)), None, None, None];
        let items: Vec<Item> = IDS.iter().zip(&infos).map(|(id, info)| Item { machine: id.starts_with("vps").then_some("vps"), info: info.as_ref(), shown: true, folder: folders.place(id) }).collect();
        let folded: Vec<String> = folded.iter().map(|f| (*f).to_owned()).collect();
        let rows: Vec<Placed> = ordered(&items).into_iter().filter(|r| items[r.item].machine.is_none()).collect();
        let hides = |hidden: &[usize]| hidden.iter().map(|&i| format!("-{}", IDS[i])).collect::<String>();
        lines(&items, &rows, &IDS, folders, None, &folded, Some(active))
            .into_iter()
            .map(|l| match l {
                Line::Folder { name, count, hidden, .. } => format!("[{name} {count}]{}", hides(&hidden)),
                Line::Space { row, hidden, .. } => format!("{}{}", IDS[row.item], hides(&hidden)),
            })
            .collect()
    }

    fn put(f: &mut Folders, spaces: &[&str], folder: Option<&str>) {
        f.put(&spaces.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), None, folder).unwrap();
    }

    /// Every space is in the list once, as a row or as one a fold says it hides, whatever is folded; the active one is always a row.
    #[test]
    fn a_fold_says_what_it_hides_and_never_hides_the_active_space() {
        let mut f = Folders::default();
        assert_eq!(list(&f, &[], "b"), ["a", "a1", "a2", "b", "c"]);
        assert_eq!(list(&f, &["space:a"], "b"), ["a-a1-a2", "b", "c"]);
        assert_eq!(list(&f, &["space:a"], "a2"), ["a-a1", "a2", "b", "c"]);
        let work = f.create("Work", None).unwrap();
        let empty = f.create("Empty", None).unwrap();
        put(&mut f, &["a", "a1", "a2"], Some(&work));
        assert_eq!(list(&f, &[], "b"), ["b", "c", "[Work 1]", "a", "a1", "a2", "[Empty 0]"]);
        assert_eq!(list(&f, &["folder:f1"], "b"), ["b", "c", "[Work 1]-a-a1-a2", "[Empty 0]"]);
        assert_eq!(list(&f, &["folder:f1"], "a1"), ["b", "c", "[Work 1]-a2", "a", "a1", "[Empty 0]"]);
        assert_eq!(list(&f, &["folder:f1", "space:a"], "a"), ["b", "c", "[Work 1]-a1-a2", "a", "[Empty 0]"]);
        put(&mut f, &["c"], Some(&work));
        f.relocate(&empty, &work, true).unwrap();
        assert_eq!(list(&f, &["space:a"], "b"), ["b", "[Empty 0]", "[Work 2]", "a-a1-a2", "c"]);
        f.remove(&work).unwrap();
        assert_eq!(list(&f, &[], "b"), ["a", "a1", "a2", "b", "c", "[Empty 0]"], "a folder that goes leaves its spaces");
    }

    #[test]
    fn a_refused_change_leaves_the_folders_as_they_were() {
        let mut f = Folders::default();
        let (work, home) = (f.create(" Work ", None).unwrap(), f.create("Home", None).unwrap());
        let far = f.create("Work", Some("vps")).unwrap();
        put(&mut f, &["b"], Some(&work));
        let was = f.clone();
        assert!(f.create("work", None).is_err() && f.create("  ", None).is_err());
        assert!(f.rename(&home, "Work").is_err() && f.rename("f9", "x").is_err());
        assert!(f.put(&["b".to_owned()], None, Some(&far)).is_err() && f.put(&["b".to_owned()], None, Some("f9")).is_err());
        assert!(f.relocate(&home, &far, true).is_err() && f.relocate(&home, &home, true).is_err() && f.remove("f9").is_err());
        assert_eq!(f, was);
        assert!(f.rename(&work, "WORK").is_ok(), "a folder may change the case of its own name");
        assert_eq!((f.beside(&home, true).map(|f| f.id.as_str()), f.beside(&home, false)), (Some(work.as_str()), None), "another machine's folder is no neighbour");
        assert_eq!(serde_json::from_str::<Folders>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
        // A space is in one folder.
        put(&mut f, &["b"], Some(&home));
        assert_eq!((f.of("b").map(|f| f.id.as_str()), f.get(&work).unwrap().spaces.len()), (Some(home.as_str()), 0));
    }

    #[test]
    fn a_fold_says_the_most_urgent_word_under_it() {
        for (words, want) in [(&["working", "blocked", "failed"][..], "blocked"), (&["done", "failed"], "failed"), (&["working", "done", "idle"], "done"), (&["idle", ""], ""), (&[], "")] {
            assert_eq!(urgent(words.iter().copied()), want, "{words:?}");
        }
    }
}
