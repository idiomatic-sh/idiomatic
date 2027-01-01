//! Parsed starter argument types for `select`, `LanguageScope`, and `GlobScope`.

use super::super::ir_expr::types::InlinePred;
use super::super::ir_handle::types::{DirFilterCompat, StarLang, StarLineScope, StarStage};
use super::super::ir_ids::types::TickCount;
use ryo::query::select::{GlobScope, Kinds};

/// Closed root selector origin for streaming `glob(...)` construction (`select.glob` vs `lang.glob`).
#[derive(Clone, Copy)]
pub(crate) enum GlobOrigin<'a> {
    /// Unscoped `select.glob(...)`.
    Root,
    /// Language-scoped `select.lang(...).glob(...)`.
    Lang(&'a StarLang),
}

/// Parsed `glob(pattern, **opts)` scope and stage metadata shared by `select.glob` and `lang.glob`.
pub(crate) struct ParsedGlobArgs {
    /// Streamed canonical `GlobScope` built directly from borrowed call arguments.
    pub(crate) scope: GlobScope,
    /// Total owned native byte footprint of `scope`.
    pub(crate) payload_bytes: TickCount,
    /// Whether directory companion `.has`/`.no` checks are compatible with the chosen filters.
    pub(crate) dir_compat: DirFilterCompat,
    /// File glob vs trailing-slash directory glob.
    pub(crate) stage: StarStage,
}

/// Parsed `line(outside = None, inside = None, **preds)` arguments.
pub(crate) struct ParsedLineArgs {
    /// Line containment scope.
    pub(crate) scope: StarLineScope,
    /// Inline lexical predicates.
    pub(crate) preds: Vec<InlinePred>,
}

/// Parsed `ast(kind, **preds)` arguments.
pub(crate) struct ParsedAstArgs {
    /// Root syntax kind selection.
    pub(crate) kinds: Kinds,
    /// Proportional byte footprint of kind strings in `kinds`.
    pub(crate) kind_bytes: TickCount,
    /// Inline AST predicates.
    pub(crate) preds: Vec<InlinePred>,
}

/// Target stage when promoting a `GlobScope` via `.ast(...)`, `.contents(...)`, or `.line(...)`.
pub(crate) enum GlobChainPromotion {
    /// `.ast(kind, **preds)`.
    Ast(Kinds, TickCount, Vec<InlinePred>),
    /// `.contents(**preds)`.
    Contents(Vec<InlinePred>),
    /// `.line(outside, inside, **preds)`.
    Line(StarLineScope, Vec<InlinePred>),
}
