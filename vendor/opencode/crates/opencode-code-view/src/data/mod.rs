//! Pure, host-independent data models for code and diff surfaces:
//! - [`delimited`]: decoded CSV / TSV table document and `SlabFind` cell index.
//! - [`label_find`]: cell/label find coordinator over [`opencode_search::SlabFind`] and
//!   [`crate::DocFind`].

pub mod delimited;
pub mod label_find;

/// Bigger rendered previews (Markdown, CSV/TSV tables, inert HTML, Mermaid diagrams) fall back
/// to the virtualized source viewer above this byte threshold (1 MiB).
pub const RENDER_LIMIT: usize = 1024 * 1024;

pub use delimited::Table;
pub use label_find::{Document, LabelDoc, LabelFind, TableFind};
