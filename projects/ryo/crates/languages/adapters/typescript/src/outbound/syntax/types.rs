//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::file_view::types::{CarrierFacts, FlowFacts, TokenSpellings};
use crate::domain::syntax::types::Kind;
use ryo_language::Offset;

/// The bytes of a typescript file, borrowed: what the port reads into a tree. The language reads typescript as UTF-8; bytes that are not are
/// part of the file the parser could not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxSource<'a>(pub &'a [u8]);

/// Whether control-flow facts were populated for the current file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FlowPresence {
    /// No control-flow facts were built.
    #[default]
    Absent,
    /// Control-flow facts in `WalkBuffers::flow` belong to the current file.
    Present,
}

/// Whether the walk asked the syntax port to build control-flow facts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FlowWant {
    /// Skip control-flow graph construction.
    #[default]
    Omitted,
    /// Build control-flow graph facts.
    Needed,
}

/// Whether the walk asked the syntax port to parse embedded regular-expression patterns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PatternWant {
    /// Skip regular-expression pattern parsing.
    #[default]
    Omitted,
    /// Parse and embed regular-expression pattern trees.
    Needed,
}

/// Whether the walk asked the syntax port for `oxc_semantic` scoping and early-error checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SemanticWant {
    /// Skip `oxc_semantic` construction on pure syntax walks.
    #[default]
    Omitted,
    /// Run `oxc_semantic` for binding resolution, patterns, control flow, or semantic diagnostics.
    Needed,
}

/// Opaque handle stored in `WalkBuffers::sibling_pieces` while writing a node's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SiblingHandle(pub u32);

/// Reusable scratch buffers carried from file to file across walks so repeated files do not reallocate per-file tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WalkBuffers {
    /// Control-flow facts populated when `wants.flow == FlowWant::Needed`.
    pub flow: FlowFacts,
    /// Whether `flow` holds facts for the current file.
    pub has_flow: FlowPresence,
    /// Parsed regular-expression carrier facts populated when `wants.patterns == PatternWant::Needed`.
    pub patterns: Vec<CarrierFacts>,
    /// Decoded token spellings beside the numbered tree.
    pub decoded: TokenSpellings,
    /// Flat sibling piece-handle stack reused during numbered tree writing and projection sorting.
    pub sibling_pieces: Vec<SiblingHandle>,
    /// Open-node traversal stack reused across AST visits.
    pub open_nodes: Vec<SiblingHandle>,
    /// Flat sibling-kind stack reused during numbered tree writing.
    pub sibling_kinds: Vec<Kind>,
    /// Flat sibling-start stack reused during numbered tree writing.
    pub sibling_starts: Vec<Offset>,
    /// Flat sibling-end stack reused during numbered tree writing.
    pub sibling_ends: Vec<Offset>,
}

/// What a walk keeps for the fillers besides the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wants {
    /// Whether to collect control-flow facts.
    pub flow: FlowWant,
    /// Whether to parse regular-expression patterns under their carriers.
    pub patterns: PatternWant,
    /// Whether to run `oxc_semantic` for scoping and semantic early errors.
    pub semantics: SemanticWant,
}
