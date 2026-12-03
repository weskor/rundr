/// A range newer than the pinned one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub base: String,
    pub head: String,
    pub commits: usize,
}
pub mod drift;
