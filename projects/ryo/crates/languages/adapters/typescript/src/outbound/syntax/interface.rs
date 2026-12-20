//! Parser extensions for embedded dialects and lazy semantic projections.
use crate::domain::file_view::types::{
    FlowFacts, FlowInput, ParserScratch, PatternFacts, ScriptInput, SemanticFacts, TokenSpellings,
};
use crate::domain::file_view::types::{FlowSemanticsOutput, PatternSemantics};
use crate::domain::syntax::types::Dialect;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort;
use ryo_language::{FileColumns, NameText, TreeReadServicePort as TreeRead};
/// Additional dialect and semantic projections selected with the syntax reader.
pub(crate) trait SyntaxOutboundPort: Send + Sync + 'static {
    /// Reader bound to the host-selected script grammar, writer and reusable parser storage.
    type Script<'a, Tree: TreeRead>: ReadServicePort
        + From<(
            &'a Self,
            &'a mut Tree,
            &'a mut ParserScratch<Self::Projection>,
            Dialect,
        )>;
    /// Retained parser storage that subsequent passes can borrow.
    type Projection: Default + Send + 'static;
    /// Release oversized parser buffers at the end of the file.
    fn release(&self) -> fn(&mut Self::Projection);
    /// Decode only the readable prefix of the script when testing a constructor.
    fn readable<'a>(&self, script: ByteSlice<'a>) -> NameText<'a>;

    /// Lazily computes `oxc_semantic` binding facts and semantic early errors (`with_cfg(false)`,
    /// `with_build_nodes(false)`) mapped onto `tree`'s positions, reusing `scratch`.
    fn read_semantics(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        buffers: &mut Self::Projection,
        out: &mut SemanticFacts,
    );

    /// Lazily computes `oxc_semantic` control-flow graph facts (`with_cfg(true)`,
    /// `with_build_nodes(true)`) at the granularity specified by `input.scope`, reusing `scratch`.
    /// When `semantics_out` is `Collect`, also populates binding facts and semantic early errors in
    /// the same `oxc_semantic` pass.
    fn read_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileColumns,
        buffers: &mut Self::Projection,
        out: &mut FlowFacts,
        semantics_out: FlowSemanticsOutput<'_>,
    );

    /// Lazily parses regular-expression patterns from `tree` and `text`, assigning synthetic
    /// pattern node positions in the high-bit namespace.
    fn read_patterns(
        &self,
        text: ByteSlice<'_>,
        tree: &FileColumns,
        decoded: &TokenSpellings,
        semantics: PatternSemantics<'_>,
        out: &mut PatternFacts,
    );

    /// Declares identifier classification for source-word screening.
    fn source_words(&self) -> SourceWords;

    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);
}
