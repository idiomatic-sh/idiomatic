//! What the `syntax` port asks of the outside: TypeScript text and the dialect it is read in, the
//! numbered syntax-only `FileTree` out, plus independent lazy semantic, CFG, and pattern passes.

use super::types::{FlowInput, SyntaxSource, WalkBuffers};
use crate::domain::file_view::types::{FlowFacts, PatternFacts, SemanticFacts, TokenSpellings};
use crate::domain::syntax::types::Dialect;
use ryo_language::{FileTree, FileTreeWriter, SourceWords, WalkError, WalkScratch};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Per-worker reusable projection and lazy-pass scratch owned by the adapter across file walks.
    type Scratch: WalkScratch;

    /// Reads TypeScript text into the numbered syntax-only `FileTree` (parser + `ESTree` projection
    /// only; zero `oxc_semantic`, zero CFG, zero regex parsing).
    ///
    /// # Errors
    ///
    /// Returns `WalkError` only if the underlying parser adapter fails to run.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        buffers: &mut WalkBuffers,
        scratch: &mut Self::Scratch,
    ) -> Result<(), WalkError>;

    /// Lazily computes `oxc_semantic` binding facts and semantic early errors (`with_cfg(false)`,
    /// `with_build_nodes(false)`) mapped onto `tree`'s positions, reusing `scratch`.
    fn read_semantics(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree<impl ryo_language::Instruments>,
        scratch: &mut Self::Scratch,
        out: &mut SemanticFacts,
    );

    /// Lazily computes `oxc_semantic` control-flow graph facts (`with_cfg(true)`,
    /// `with_build_nodes(true)`) at the granularity specified by `input.scope`, reusing `scratch`.
    /// When `semantics_out` is `Some`, also populates binding facts and semantic early errors in
    /// the same `oxc_semantic` pass.
    fn read_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileTree<impl ryo_language::Instruments>,
        scratch: &mut Self::Scratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    );

    /// Lazily parses regular-expression patterns from `tree` and `text`, assigning synthetic
    /// pattern node positions in the high-bit namespace.
    fn read_patterns(
        &self,
        text: SyntaxSource<'_>,
        tree: &FileTree<impl ryo_language::Instruments>,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    );

    /// Declares identifier classification for source-word screening.
    fn source_words(&self) -> SourceWords;
}
