//! Borrowed traversals of the current Oxc program.
use super::types::OxcBuffers;
use crate::domain::file_view::types::{ParserScratch, WalkBuffers};
use oxc_ast::AstKind;
use oxc_ast::ast::Decorator;
use oxc_parser::ParserReturn;
use ryo_language::connection::types::{FieldRequest, FillDemand, WalkRequest};
use ryo_language::{Count, NameText, Offset, TokenDemand};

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

/// Emit nodes immediately, retaining borrowed identities for fields and requested analysis.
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
    pub(super) prefix: NameText<'ast>,
    /// Original byte length including any malformed suffix.
    pub(super) length: Offset,
    /// Projection selected for the current segment.
    pub(super) demand: TokenDemand,
    /// Whether semantic positions will be projected after syntax.
    pub(super) fills: FillDemand,
    /// Whether the engine needs grammar roles.
    pub(super) fields: FieldRequest,
    /// End of the last covered source interval.
    pub(super) cursor: Offset,
    /// Changes to the next binding node.
    pub(super) binding: Option<OxcBinding<'ast>>,
    /// Depth of the binding awaiting an annotation.
    pub(super) hold: Option<Count>,
}

/// `ESTree` includes these Oxc siblings in the next binding.
pub(super) struct OxcBinding<'a> {
    /// Decorators on the binding itself.
    pub(super) decorators: &'a [Decorator<'a>],
    /// Extended end of an annotated or optional binding.
    pub(super) end: Option<Offset>,
}

impl<'a, I, T, F> From<(&'a I, &'a T, &'a F)> for SyntaxOxcPassReader<'a, I, T, F> {
    fn from((instruments, source, lookup): (&'a I, &'a T, &'a F)) -> Self {
        Self {
            instruments,
            source,
            lookup,
        }
    }
}

impl<'a, 'ast, I, R, D, Tree>
    From<(
        &'a I,
        &'a R,
        &'a D,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
        &'a ParserReturn<'ast>,
        WalkRequest<'ast>,
        NameText<'ast>,
        TokenDemand,
    )> for SyntaxOxcWriterReader<'a, 'ast, I, R, D, Tree>
{
    fn from(
        (instruments, roles, decoder, builder, scratch, parsed, request, prefix, demand): (
            &'a I,
            &'a R,
            &'a D,
            &'a mut Tree,
            &'a mut ParserScratch<OxcBuffers>,
            &'a ParserReturn<'ast>,
            WalkRequest<'ast>,
            NameText<'ast>,
            TokenDemand,
        ),
    ) -> Self {
        Self {
            instruments,
            roles,
            decoder,
            builder,
            buffers: &mut scratch.walk,
            projection: &mut scratch.projection,
            native: if request.fills == FillDemand::Wanted || request.fields == FieldRequest::Wanted
            {
                Vec::with_capacity(parsed.tokens.len())
            } else {
                Vec::new()
            },
            prefix,
            length: u32::try_from(<&[u8]>::from(request.source).len())
                .unwrap_or(u32::MAX)
                .into(),
            demand,
            fills: request.fills,
            fields: request.fields,
            cursor: 0_u32.into(),
            binding: None,
            hold: None,
        }
    }
}
