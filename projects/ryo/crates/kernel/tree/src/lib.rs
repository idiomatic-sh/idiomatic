#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
mod cases;
pub mod locate;
mod numbering;
pub mod tree_read;
pub mod tree_text;
pub mod tree_write;

pub use locate::interface::Locate;
pub use locate::service::LocateService;
pub use locate::types::{Line, LineColumn, Place, PlaceBytes};
pub use tree_read::constants::{IMPLIED, KIND_LIMIT, NO_FIELD, TOKEN};
pub use tree_read::interface::{FileTrees, TreeRead};
pub use tree_read::service::FileTreeFactory;
pub use tree_read::types::{
    AttachedRoot, ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase,
    ElementForm, ElementOrigin, ElementSets, EmbeddedMapping, EmbeddedRoot, EmbeddedSource,
    EmbeddedSpan, EmbeddedText, Expanded, ExpansionId, Extent, FieldCode, FieldSet, FileTree,
    Flags, Implied, KindBits, KindSet, KindsPresent, MaskWord, NodeColumn, Presence, PropertyId,
    PropertyText, Rootedness, SyntaxAcceptance, TokenText, TreeImpact,
};
pub use tree_text::interface::TreeText;
pub use tree_write::interface::TreeWrite;
pub use tree_write::service::{finished, writer};
pub use tree_write::types::FileTreeWriter;
