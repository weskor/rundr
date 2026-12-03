use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// What git found above the hunk under separator `gap` of file `f`, in words: the function or type it is in. Nothing for a hunk it found nothing for.
    pub fn fold_section(&self, f: usize, gap: usize) -> Option<String> {
        let file = self.body.diff.files().get(f)?;
        let hunk = file.hunks.get(gap)?;
        let section = self.subject.index.as_ref().and_then(|i| i.files.iter().find(|x| x.path == file.path())).filter(|x| x.hunks.len() == file.hunks.len()).map_or(hunk.section.as_str(), |x| x.hunks[gap].section.as_str());
        let section = section.trim();
        (!section.is_empty()).then(|| section.to_owned())
    }
    /// Whether file `f` can be ticked as viewed: it counts toward coverage.
    pub fn tick_allowed(&self, f: usize) -> bool {
        crate::index_file(&self.subject.index, &self.body.file_map, f).is_some_and(rundr_explain::coverage::is_countable)
    }
}
