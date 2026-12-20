//! Borrowed traversals of the current Oxc program.
use super::types::OxcBuffers;
use crate::domain::file_view::types::WalkBuffers;
use oxc_ast::AstKind;
use oxc_ast::ast::Decorator;
use ryo_language::TokenDemand;
use ryo_language::connection::types::FieldRequest;

pub(super) mod flow;
pub(super) mod patterns;
pub(super) mod projection;
pub(super) mod semantics;
pub(super) mod writer;

/// The observer, source reader and spelling lookup for this file.
pub(super) struct SyntaxOxcPassReader<'a, I, T, L> {
    /// Selected file observer.
    pub(super) instruments: &'a I,
    /// Source prefix reader for regex patterns.
    pub(super) source: &'a T,
    /// Canonical spelling service.
    pub(super) lookup: &'a L,
}

/// Emit nodes immediately, retaining borrowed identities for fields and lazy analysis.
pub(super) struct SyntaxOxcWriterReader<'a, 'ast, I, R, D, Tree> {
    /// Selected file observer.
    pub(super) instruments: &'a I,
    /// Sibling role classifier.
    pub(super) roles: &'a R,
    /// Numeric property formatter.
    pub(super) decoder: &'a D,
    /// Supplied numbered writer.
    pub(super) builder: &'a mut Tree,
    /// Per-file facts and sibling workspace.
    pub(super) buffers: &'a mut WalkBuffers,
    /// Reusable parser state.
    pub(super) projection: &'a mut OxcBuffers,
    /// Oxc nodes indexed by their assigned writer position.
    pub(super) native: Vec<Option<AstKind<'ast>>>,
    /// Validated text for checking transformed names.
    pub(super) prefix: &'ast str,
    /// Original byte length including any malformed suffix.
    pub(super) length: u32,
    /// Projection selected for the current segment.
    pub(super) demand: TokenDemand,
    /// Whether the engine needs grammar roles.
    pub(super) fields: FieldRequest,
    /// End of the last covered source interval.
    pub(super) cursor: u32,
    /// Changes to the next binding node.
    pub(super) binding: Option<Binding<'ast>>,
    /// Depth of the binding awaiting an annotation.
    pub(super) hold: Option<usize>,
}

/// `ESTree` includes these Oxc siblings in the next binding.
pub(super) struct Binding<'a> {
    /// Decorators on the binding itself.
    pub(super) decorators: &'a [Decorator<'a>],
    /// Extended end of an annotated or optional binding.
    pub(super) end: Option<u32>,
}
