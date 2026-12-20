//! Reusable state for TypeScript visits.
use crate::domain::file_view::types::ParserScratch;
use crate::domain::model::types::ReadIndexes;
use crate::domain::syntax::types::MaskedScript;
use crate::outbound::embedded::types::ScriptStretches;
/// Reusable per-worker scratch kept across files so repeated walks do not reallocate buffers.
#[derive(Debug, Default)]
pub(crate) struct TypeScriptBuffers<P> {
    /// Host ranges hold offsets only, so the worker never retains borrowed file data.
    pub(crate) blocks: ScriptStretches,
    /// Masked host bytes borrowed by the parser and lazy passes for this walk.
    pub(crate) script: MaskedScript,
    /// Per-file lazy indexes (bindings, expression shapes, line starts, word assembly buffer).
    pub(crate) model: ReadIndexes,
    /// Parser outputs and worker storage reused across file visits.
    pub(crate) parser: ParserScratch<P>,
}
