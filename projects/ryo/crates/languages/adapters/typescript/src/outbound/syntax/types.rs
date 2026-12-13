//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::file_view::types::{FlowFacts, PatternFacts, SemanticFacts, TokenSpellings};
use crate::domain::syntax::types::{Dialect, Kind};
use ryo_language::Offset;

/// The bytes of a typescript file, borrowed: what the port reads into a tree. The language reads typescript as UTF-8; bytes that are not are
/// part of the file the parser could not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxSource<'a>(pub &'a [u8]);

/// Opaque handle stored in `WalkBuffers::sibling_pieces` while writing a node's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SiblingHandle(pub u32);

/// Which control-flow facts a lazy `SyntaxOutboundPort::read_flow` invocation materializes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FlowScope {
    /// Only basic blocks and CFG edges (`flow-block`, `flow-edge`): skips second AST projection
    /// (`FlatArena`), `NodeId -> FileTree` position mapping, steps, and per-node membership.
    #[default]
    GraphOnly,
    /// Only node-positioned steps and memberships (`flow-step`, `flow-member`), keeping already
    /// populated blocks and edges intact.
    NodesOnly,
    /// Complete control-flow facts (`blocks`, `edges`, `steps`, and `members`).
    Full,
}

/// Borrowed source input, dialect, and requested granularity for `SyntaxOutboundPort::read_flow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlowInput<S> {
    /// Source bytes at the port boundary or the decoded prefix during projection.
    pub text: S,
    /// Dialect used to parse `text`.
    pub dialect: Dialect,
    /// Control-flow granularity to materialize.
    pub scope: FlowScope,
}

/// Reusable scratch buffers carried from file to file across walks so repeated files do not reallocate per-file tables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WalkBuffers {
    /// Lazily populated `oxc_semantic` binding facts and semantic early errors.
    pub semantics: SemanticFacts,
    /// Lazily populated control-flow facts.
    pub flow: FlowFacts,
    /// Lazily populated regular-expression carrier outcomes and synthetic pattern elements.
    pub patterns: PatternFacts,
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
