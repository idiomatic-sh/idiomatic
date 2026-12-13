//! Read TypeScript with Oxc: syntax-only `FileTree` projection during `walk()`, plus independent
//! lazy `oxc_semantic` binding, CFG, and regex-pattern passes invoked only on demand.

use super::arena::scratch::ArenaScratch as _;
use super::arena::service::SyntaxArena;
use super::constants::{NOT_UTF8, TYPESCRIPT_SOURCE_WORD_COLUMNS};
use super::flow::service::OxcGraphCollection;
use super::patterns::service::PatternCollection;
use super::projection::service::LeafProjection;
use super::schemas::{parse_options, source_type_of};
use super::semantics::service::SemanticAnalysis;
use super::types::{FlowProjection, NodeIndex, OxcWalkScratch, ParserPasses};
use super::writer::service::TreeProjection;
use super::writer::service::{NumberedWriter, ProjectionOutput as _};
use crate::domain::file_view::types::{FlowFacts, PatternFacts, SemanticFacts, TokenSpellings};
use crate::domain::syntax::types::Dialect;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{FlowInput, SyntaxSource, WalkBuffers};
use oxc_parser::{Parser, ParserReturn, config::TokensParserConfig};
use oxc_span::Span;
use ryo_language::{
    ByteSlice, FileTree, FileTreeWriter, IdentifierTest, NameText, Offset, SourceWords,
    SyntaxAcceptance, WalkError, WordForm,
};

/// The Oxc syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxOxcParserAdapter<I, E, A, F, P, L, S, W> {
    /// Measured source reader selected for the initial parse.
    source: E,
    /// File-level passes sharing the adapter instrument kit.
    passes: ParserPasses<A, F, P, L, S, W>,
    /// Provider instrumentation.
    instruments: I,
}

/// Unit ECMAScript identifier classifier exposed through `SyntaxPort::source_words`.
struct TypeScriptIdentifierTest;

impl IdentifierTest for TypeScriptIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if oxc_syntax::identifier::is_identifier_name(<&str>::from(*text)) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

impl<
    I: ryo_language::Instruments,
    E: ryo_language::Trees + Send + Sync,
    A: SyntaxArena + Send + Sync,
    F: OxcGraphCollection + Send + Sync,
    P: PatternCollection + Send + Sync,
    L: LeafProjection + Send + Sync,
    S: std::ops::Deref<Target: SemanticAnalysis> + Send + Sync,
    W: TreeProjection + Send + Sync,
> SyntaxPort<I> for SyntaxOxcParserAdapter<I, E, A, F, P, L, S, W>
{
    type Scratch = OxcWalkScratch;

    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: &mut WalkBuffers,
        scratch: &mut Self::Scratch,
    ) -> Result<(), WalkError> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxOxcParserAdapter.read)
            )));
        let mut out = NumberedWriter::new(builder, buffers);
        self.project(text, dialect, &mut out, scratch);
        self.instruments.leave(mark, &[]);
        Ok(())
    }

    fn read_semantics(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree<I>,
        scratch: &mut Self::Scratch,
        out: &mut SemanticFacts,
    ) {
        self.passes
            .semantics
            .semantic_facts(text, dialect, tree, scratch, out);
    }

    fn read_flow(
        &self,
        input: FlowInput<SyntaxSource<'_>>,
        tree: &FileTree<I>,
        scratch: &mut Self::Scratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxOxcParserAdapter.read_flow)
            )));
        let projection = self
            .passes
            .flow
            .collect_flow(input, tree, scratch, out, semantics_out);
        self.instruments.leave(mark, &[]);
        // Finish recording the fallback and cleanup before reporting a projection invariant.
        if let FlowProjection::Recovered { walked, expected } = projection {
            debug_assert_eq!(
                walked, expected,
                "lazy CFG projection node count diverged from FileTree node_count"
            );
        }
    }

    fn read_patterns(
        &self,
        text: SyntaxSource<'_>,
        tree: &FileTree<I>,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        self.passes
            .patterns
            .pattern_facts(ByteSlice::from(text.0), tree, decoded, semantics, out);
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: &TypeScriptIdentifierTest,
            columns: TYPESCRIPT_SOURCE_WORD_COLUMNS,
        }
    }
}

/// Reports syntax acceptance and all parser and non-UTF-8 diagnostics onto `out`.
fn report_parser_diagnostics(
    parsed: &ParserReturn<'_>,
    readable: Offset,
    length: Offset,
    out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
) {
    let readable_bytes = u32::from(readable);
    out.accept(if parsed.diagnostics.is_empty() && readable == length {
        SyntaxAcceptance::Accepted
    } else {
        SyntaxAcceptance::Rejected
    });
    for diagnostic in &parsed.diagnostics {
        let span = diagnostic
            .labels
            .as_slice()
            .first()
            .map_or(Span::new(0_u32, readable_bytes), |label| {
                Span::new(label.offset(), label.offset().saturating_add(label.len()))
            });
        let message = diagnostic.to_string();
        out.diagnose(
            NameText::from(message.as_str()),
            Offset::from(span.start),
            Offset::from(span.end),
        );
    }
    if readable < length {
        out.diagnose(NameText::from(NOT_UTF8), readable, length);
    }
}

impl<
    I: ryo_language::Instruments,
    E: ryo_language::Trees + Send + Sync,
    A: SyntaxArena + Send + Sync,
    F: OxcGraphCollection + Send + Sync,
    P: PatternCollection + Send + Sync,
    L: LeafProjection + Send + Sync,
    S: std::ops::Deref<Target: SemanticAnalysis> + Send + Sync,
    W: TreeProjection + Send + Sync,
> SyntaxOxcParserAdapter<I, E, A, F, P, L, S, W>
{
    /// Bind the selected parser collaborators.
    pub(crate) const fn new(
        instruments: I,
        source: E,
        passes: ParserPasses<A, F, P, L, S, W>,
    ) -> Self {
        Self {
            source,
            passes,
            instruments,
        }
    }

    /// Reads TypeScript text into reused `scratch`, drops parser memory before writing `FileTreeWriter`,
    /// and shrinks oversized scratch allocations back to soft caps before returning.
    fn project(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
        scratch: &mut OxcWalkScratch,
    ) {
        let source = self.source.readable_text(ByteSlice::from(text.0)).0;
        let source_str = <&str>::from(source);
        let source_type = source_type_of(dialect);
        let readable = Offset::from(u32::try_from(source_str.len()).unwrap_or(u32::MAX));
        let length = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let root = {
            let allocator = scratch.take_allocator();
            let parsed = Parser::new(&allocator, source_str, source_type)
                .with_options(parse_options())
                .with_config(TokensParserConfig)
                .parse();
            report_parser_diagnostics(&parsed, readable, length, out);
            let root = self.project_program(&parsed, source, source_type, length, out, scratch);
            drop(parsed);
            scratch.return_allocator(allocator);
            root
        };
        scratch.clear_and_shrink_leaf_scratch();
        self.passes
            .writer
            .write_tree(out, &scratch.arena, root, source);
        scratch.clear_and_shrink_arena_scratch();
    }

    /// Projects an already-parsed Oxc `ParserReturn` into reused `scratch.arena` and attaches leaves.
    fn project_program(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        source_type: oxc_span::SourceType,
        length: Offset,
        out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
        scratch: &mut OxcWalkScratch,
    ) -> NodeIndex {
        let root = self.passes.arena.build_arena(
            parsed,
            source,
            source_type,
            length,
            scratch,
            &mut out.scratch_handles(),
        );
        self.passes
            .projection
            .attach_leaves(parsed, source, length, root, scratch, out);
        root
    }
}
