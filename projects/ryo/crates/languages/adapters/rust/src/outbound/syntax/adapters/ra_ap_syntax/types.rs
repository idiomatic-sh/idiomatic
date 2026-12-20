//! Data borrowed or owned by a single rust-analyzer visit.
use ra_ap_syntax::{GreenNode, SyntaxNode};
use ryo_language::{ChildOrdinal, Offset, Position};
use std::borrow::Cow;

/// Original text or a byte-preserving repair.
#[derive(Clone, Debug)]
pub(super) struct Repaired<'a>(pub Cow<'a, str>);

/// A live root with its original file origin and macro host.
pub(super) struct MacroArgument {
    /// Invoking macro in the numbered tree.
    pub(super) host: Position,
    /// Absolute byte offset of this argument.
    pub(super) base: Offset,
    /// Parsed argument kept alive through projection.
    pub(super) node: SyntaxNode,
}

/// Cursor over the mixed children of a live node.
pub(super) struct Frame {
    /// Shared subtree from the parser.
    pub(super) node: GreenNode,
    /// Absolute position of this node.
    pub(super) at: Position,
    /// Next mixed child ordinal.
    pub(super) next: ChildOrdinal,
}

/// Syntax tree and the result of syntax recovery.
pub(super) struct ParsedRust {
    /// Live root.
    pub(super) root: SyntaxNode,
    /// A recovered tree is valid for the file but cannot supply a macro argument.
    pub(super) status: ParseStatus,
}

/// Whether an entry point needed diagnostics.
#[derive(PartialEq, Eq)]
pub(super) enum ParseStatus {
    /// Parsed without diagnostics.
    Clean,
    /// One or more diagnostics.
    Recovered,
}
