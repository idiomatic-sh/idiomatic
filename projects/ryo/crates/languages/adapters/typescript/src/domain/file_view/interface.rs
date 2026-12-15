//! Contract for reading a walked TypeScript file's numbered tree for relation fillers.

use super::types::{
    FlowFacts, FlowInput, OpenedTree, ParserScratch, PatternFacts, ScriptInput, SemanticFacts,
    TokenSpellings, TypeScriptFile,
};
use crate::domain::syntax::types::{Dialect, Kind};
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{ByteSpan, Dictionary, NameText, NodeId, Position, Symbol};
use ryo_language::{FileColumns, SourceWords, WalkScratch};

/// Helper reads over a walked `TypeScriptFile`.
pub(crate) trait FileViewServicePort: Clone + Send + Sync + 'static {
    /// Recorder used by the tree writer.
    type Instruments: ryo_language::Instruments;
    /// Iterates elements whose kind is in `kinds`, in tree order per kind.
    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f;

    /// Source text spanned by `at`, or empty if the span is out of bounds or not UTF-8.
    fn written<'f>(&self, file: &TypeScriptFile<'f>, at: Position) -> NameText<'f>;

    /// Node cell encoding `(file.file, at)`.
    fn node_cell(&self, file: &TypeScriptFile<'_>, at: Position) -> NodeId;

    /// Byte span of element `at`.
    fn span_at(&self, file: &TypeScriptFile<'_>, at: Position) -> ByteSpan;

    /// Interns `text` in the per-file `words` dictionary as a `Symbol`.
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol;

    /// Commit the writer and report the final size of the view.
    fn open<'f>(&self, writer: &'f mut impl ryo_language::TreeRead) -> OpenedTree<'f>;

    /// Emit the file's syntax error rows in their original order.
    fn syntax_error_rows(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::SyntaxErrorRow>,
    );
}

/// A worker shares the same parser storage between syntax and on-demand analysis.
pub(crate) trait ScriptParserServicePort<I: ryo_language::Instruments>:
    LazyFactsServicePort + SyntaxOutboundPort<I, Scratch = ParserScratch<Self::Projection>>
{
    /// Select a script grammar for one bound reader, including scripts embedded in host markup.
    fn with_dialect<Tree>(
        reader: Self::Reader<'_, Tree>,
        dialect: Dialect,
    ) -> Self::Reader<'_, Tree>
    where
        Tree: ryo_language::TreeRead;
}

/// TypeScript analysis available on demand after the shared syntax reader finishes.
pub(crate) trait LazyFactsServicePort {
    /// Retained parser storage that subsequent passes can borrow.
    type Projection: WalkScratch;

    /// Lazily computes `oxc_semantic` binding facts and semantic early errors (`with_cfg(false)`,
    /// `with_build_nodes(false)`) mapped onto `tree`'s positions, reusing `scratch`.
    fn read_semantics(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        scratch: &mut Self::Projection,
        out: &mut SemanticFacts,
    );

    /// Lazily computes `oxc_semantic` control-flow graph facts (`with_cfg(true)`,
    /// `with_build_nodes(true)`) at the granularity specified by `input.scope`, reusing `scratch`.
    /// When `semantics_out` is `Some`, also populates binding facts and semantic early errors in
    /// the same `oxc_semantic` pass.
    fn read_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileColumns,
        scratch: &mut Self::Projection,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    );

    /// Lazily parses regular-expression patterns from `tree` and `text`, assigning synthetic
    /// pattern node positions in the high-bit namespace.
    fn read_patterns(
        &self,
        text: ryo_language::ByteSlice<'_>,
        tree: &FileColumns,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    );

    /// Declares identifier classification for source-word screening.
    fn source_words(&self) -> SourceWords;
}
