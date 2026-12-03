use crate::{Change, Views};



impl<V: Views> Change<V> {
    /// The first commit's subject and body: what a change with no request is titled and described by.
    pub fn first_commit(&self) -> Option<(&str, &str)> {
        self.all_ref().subject.change.as_ref().and_then(|c| c.commits.first()).map(|c| (c.subject.as_str(), c.body.as_str()))
    }
}
