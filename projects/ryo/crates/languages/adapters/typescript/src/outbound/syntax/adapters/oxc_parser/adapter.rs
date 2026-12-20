//! Project the live Oxc program into the supplied numbered writer.
use super::constants::{
    ALLOCATOR_RETAIN_BYTES, ARENA_RETAIN_ITEMS, NOT_UTF8, TYPESCRIPT_SOURCE_WORD_COLUMNS,
};
use super::passes::flow::OxcGraphCollectionServicePort as _;
use super::passes::patterns::PatternCollectionServicePort as _;
use super::passes::projection::TokenProjectionServicePort as _;
use super::passes::semantics::SemanticFactsServicePort as _;
use super::passes::writer::SiblingFieldsServicePort as _;
use super::passes::{SyntaxOxcPassReader, SyntaxOxcWriterReader};
use super::schemas;
use super::types::{AnalysisRequest, LiveProgram, OxcBuffers};
use crate::domain::file_view::types::{ParserScratch, PatternFacts, SemanticFacts, WalkBuffers};
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;

use crate::domain::syntax::types::{Dialect, ScriptPath};
use crate::outbound::syntax::interface::{ScriptReadServicePort, SyntaxOutboundPort};
use oxc_allocator::Allocator;
use oxc_ast_visit::Visit as _;
use oxc_parser::config::RuntimeParserConfig;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::SemanticBuilder;
use oxc_span::Span;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SyntaxAcceptance;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{FieldRequest, WalkRequest};
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{TreeLookupServicePort as Lookup, author::types::ValidatedSource};

use std::mem;
use std::sync::mpsc::{self, SyncSender};
use std::thread::{self, Builder};

/// The Oxc syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxOxcParserAdapter<I, T, F, R, D> {
    /// Selected number formatter shared with the syntax reader.
    pub(super) decoder: D,
    /// Worker-bound child role classifier.
    pub(super) roles: R,
    /// The instrument kit supplied by the language composition root.
    pub(super) instruments: I,
    /// Supplies the script text for regular-expression parsing.
    pub(super) source: T,
    /// Reads canonical decoded spellings for pattern carriers.
    pub(super) lookup: F,
}

/// Unit ECMAScript identifier classifier exposed through `SyntaxOutboundPort::source_words`.
fn classify_identifiers(texts: &[NameText<'_>], out: &mut [WordForm]) {
    for (text, slot) in texts.iter().zip(out.iter_mut()) {
        *slot = if oxc_syntax::identifier::is_identifier_name(<&str>::from(*text)) {
            WordForm::Identifier
        } else {
            WordForm::NotIdentifier
        };
    }
}

impl<
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> SyntaxReadServicePort<I> for SyntaxOxcParserAdapter<I, T, F, R, D>
{
    type Scratch = ParserScratch<OxcBuffers>;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxOxcParserReader<'a, Tree, I, T, F, R, D>;
}

/// A single visit to a file using the worker's parser storage.
pub(super) struct SyntaxOxcParserReader<'a, Tree, I, T, F, R, D> {
    /// Parser and instruments selected by the worker.
    parser: &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
    /// The walk resolves the grammar for the current file before reading.
    dialect: Option<Dialect>,
    /// Numbered syntax output.
    builder: &'a mut Tree,
    /// Storage retained across visits.
    buffers: &'a mut ParserScratch<OxcBuffers>,
}

impl<'a, Tree, I, T, F, R, D>
    From<(
        &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
    )> for SyntaxOxcParserReader<'a, Tree, I, T, F, R, D>
{
    fn from(
        (parser, builder, buffers): (
            &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
            &'a mut Tree,
            &'a mut ParserScratch<OxcBuffers>,
        ),
    ) -> Self {
        Self {
            parser,
            dialect: None,
            builder,
            buffers,
        }
    }
}

impl<'a, Tree, I, T, F, R, D>
    From<(
        &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
        Dialect,
    )> for SyntaxOxcParserReader<'a, Tree, I, T, F, R, D>
{
    fn from(
        (parser, builder, buffers, dialect): (
            &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
            &'a mut Tree,
            &'a mut ParserScratch<OxcBuffers>,
            Dialect,
        ),
    ) -> Self {
        Self {
            parser,
            dialect: Some(dialect),
            builder,
            buffers,
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> BoundSyntaxServicePort for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        self.parse(request, |_, _, _| {})
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> ScriptReadServicePort<SyntaxOxcParserAdapter<I, T, F, R, D>, Tree>
    for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D>
{
    fn read_with(
        &mut self,
        request: &WalkRequest<'_>,
        visit: impl for<'f> FnOnce(
            &'f mut Tree,
            &'f mut WalkBuffers,
            Option<SyncSender<AnalysisRequest>>,
        ),
    ) -> Result<(), WalkError> {
        if self.builder.token_demand() == TokenDemand::NodesOnly {
            self.read(request)?;
            visit(self.builder, &mut self.buffers.walk, None);
            return Ok(());
        }
        // File models must be Send. Oxc's arena and node cells stay together on
        // the parsing thread until the visitor requests analysis or drops the sender.
        thread::scope(|scope| {
            let (ready, file) = mpsc::sync_channel(1);
            let parser = self.parser;
            let handle = Builder::new()
                .spawn_scoped(scope, move || {
                    self.parse(request, move |writer, buffers, live| {
                        let (analyze, demand) = mpsc::sync_channel::<AnalysisRequest>(1);
                        if ready.send((writer, buffers, analyze)).is_ok()
                            && let Ok(mut fill) = demand.recv()
                        {
                            parser.analyze_program(live, &mut fill.buffers);
                            assert!(
                                fill.reply.send(fill.buffers).is_ok(),
                                "fill is waiting for facts"
                            );
                        }
                    })
                })
                .map_err(|_spawn| WalkError::Library)?;
            if let Ok((writer, buffers, analyze)) = file.recv() {
                visit(writer, buffers, Some(analyze));
            }
            handle.join().map_err(|_panic| WalkError::Library)?
        })
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> SyntaxOxcParserReader<'_, Tree, I, T, F, R, D>
{
    /// Write syntax once and keep the program live until the visitor releases it.
    fn parse<'file>(
        &'file mut self,
        request: &WalkRequest<'_>,
        visit: impl FnOnce(&'file mut Tree, &'file mut WalkBuffers, LiveProgram<'_>),
    ) -> Result<(), WalkError> {
        let dialect = self
            .dialect
            .or_else(|| ScriptPath(request.path).into())
            .ok_or(WalkError::Unsupported)?;
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcParserAdapter.read)
        )));

        let writer = &mut *self.builder;
        let demand = writer.token_demand();
        writer.defer_tokens();
        let source = ValidatedSource::from(request.source);
        let prefix = <&str>::from(&source);
        let length = u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX);
        let source_type = schemas::source_type_of(dialect);
        let projection = &mut self.buffers.projection;
        release(projection);
        let allocator = mem::take(&mut projection.allocator);
        // A lone unfinished template has no complete lexemes. Oxc stops at
        // Undetermined and its token collector requires a final EOF token.
        // Keep the parser diagnostic and project the unlexed gap normally.
        let collect = demand == TokenDemand::WithTokens && !unfinished_template(prefix);
        let parsed = Parser::new(&allocator, prefix, source_type)
            .with_options(schemas::parse_options())
            .with_config(RuntimeParserConfig::new(collect))
            .parse();
        let mut walk = SyntaxOxcWriterReader {
            instruments: &self.parser.instruments,
            roles: &self.parser.roles,
            decoder: &self.parser.decoder,
            builder: writer,
            buffers: &mut self.buffers.walk,
            projection,
            native: Vec::with_capacity(parsed.tokens.len()),
            prefix,
            length,
            demand,
            fields: request.fields,
            cursor: 0,
            binding: None,
            hold: None,
        };
        walk.clear();
        walk.report_parser_diagnostics(
            &parsed,
            u32::try_from(prefix.len()).unwrap_or(u32::MAX).into(),
            length.into(),
        );
        let nodes = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            "::",
            stringify!(SyntaxOxcParserAdapter.write_nodes)
        )));
        walk.visit_program(&parsed.program);
        self.parser.instruments.leave(nodes, &[]);
        if demand == TokenDemand::WithTokens {
            walk.project_tokens(&parsed);
        }
        if request.fields == FieldRequest::Wanted {
            walk.classify(prefix.into());
        }
        self.parser.instruments.leave(mark, &[]);
        let program = LiveProgram {
            program: &parsed.program,
            native: walk.native,
            positions: &mut projection.positions,
        };
        visit(writer, &mut self.buffers.walk, program);
        drop(parsed);
        projection.allocator = allocator;
        release(projection);
        Ok(())
    }
}

impl<I: Instruments, T, F, R, D> SyntaxOxcParserAdapter<I, T, F, R, D> {
    /// Resolve the writer positions after Oxc assigns semantic IDs.
    fn analyze_program(&self, live: LiveProgram<'_>, buffers: &mut WalkBuffers) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            "::",
            stringify!(SyntaxOxcParserAdapter.analyze)
        )));
        let analysis = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(true)
            .with_cfg(true)
            .build(live.program);
        self.instruments.leave(mark, &[]);
        let positions = live.positions;
        positions.resize(analysis.semantic.nodes().len(), None);
        for (index, kind) in live.native.into_iter().enumerate() {
            if let Some(kind) = kind
                && let Some(slot) = positions.get_mut(kind.node_id().index())
            {
                *slot = Some(Position::from(u32::try_from(index).unwrap_or(u32::MAX)));
            }
        }
        let pass = SyntaxOxcPassReader {
            instruments: &self.instruments,
            source: &self.source,
            lookup: &self.lookup,
        };
        pass.semantic_facts(&analysis, positions, &mut buffers.semantics);
        pass.project_graph(&analysis.semantic, positions, &mut buffers.flow);
    }
}

/// Does the first template chunk consume all remaining text without a delimiter?
fn unfinished_template(source: &str) -> bool {
    let Some(chunk) = source
        .trim_start_matches(|character: char| character.is_whitespace() || character == '\u{feff}')
        .strip_prefix('`')
    else {
        return false;
    };
    let mut bytes = chunk.bytes().peekable();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => {
                let _escaped = bytes.next();
            }
            b'`' => return false,
            b'$' if bytes.peek() == Some(&b'{') => return false,
            _ => {}
        }
    }
    true
}

/// Clear visit data and cap retained parser allocations.
fn release(buffers: &mut OxcBuffers) {
    if buffers.allocator.capacity() > ALLOCATOR_RETAIN_BYTES {
        buffers.allocator = Allocator::default();
    } else {
        buffers.allocator.reset();
    }
    buffers.open.clear();
    buffers.open.shrink_to(ARENA_RETAIN_ITEMS);
    buffers.owners.clear();
    buffers.owners.shrink_to(ARENA_RETAIN_ITEMS);
    buffers.positions.clear();
    buffers.positions.shrink_to(ARENA_RETAIN_ITEMS);
    buffers.token_counts.clear();
    buffers.token_counts.shrink_to(ARENA_RETAIN_ITEMS);
}
impl<
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> SyntaxOutboundPort for SyntaxOxcParserAdapter<I, T, F, R, D>
{
    type Projection = OxcBuffers;
    type Analysis = SyncSender<AnalysisRequest>;

    fn analyze(&self, program: SyncSender<AnalysisRequest>, buffers: &mut WalkBuffers) {
        let (reply, result) = mpsc::sync_channel(1);
        let sent = program.send(AnalysisRequest {
            buffers: mem::take(buffers),
            reply,
        });
        assert!(
            sent.is_ok(),
            "analysis requested within a live parser visit"
        );
        // A disconnect means the parser unwound. The enclosing join reports the failure.
        if let Ok(facts) = result.recv() {
            *buffers = facts;
        }
    }
    type Script<'a, Tree: TreeRead> = SyntaxOxcParserReader<'a, Tree, I, T, F, R, D>;
    fn release(&self) -> fn(&mut Self::Projection) {
        release
    }
    fn read_patterns(
        &self,
        text: ByteSlice<'_>,
        tree: &FileColumns,
        semantics: &SemanticFacts,
        out: &mut PatternFacts,
    ) {
        SyntaxOxcPassReader {
            instruments: &self.instruments,
            source: &self.source,
            lookup: &self.lookup,
        }
        .pattern_facts(text, tree, semantics, out);
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            columns: TYPESCRIPT_SOURCE_WORD_COLUMNS,
        }
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        classify_identifiers(texts, out);
    }
}

impl<I, R, D, Tree: TreeRead> SyntaxOxcWriterReader<'_, '_, I, R, D, Tree> {
    /// Discard facts of the previous file before publishing new ones.
    fn clear(&mut self) {
        let buffers = &mut *self.buffers;
        buffers.semantics.references.clear();
        buffers.semantics.redeclarations.clear();
        buffers.semantics.diagnostics.clear();
        buffers.flow.blocks.clear();
        buffers.flow.edges.clear();
        buffers.flow.steps.clear();
        buffers.flow.members.clear();
        buffers.patterns.carriers.clear();
        buffers.patterns.elements.clear();
    }
    /// Reports syntax acceptance and all parser and non-UTF-8 diagnostics onto `out`.
    fn report_parser_diagnostics(
        &mut self,
        parsed: &ParserReturn<'_>,
        readable: Offset,
        length: Offset,
    ) {
        let readable_bytes = u32::from(readable);
        self.builder.set_syntax_acceptance(
            if parsed.diagnostics.is_empty() && readable == length {
                SyntaxAcceptance::Accepted
            } else {
                SyntaxAcceptance::Rejected
            },
        );
        for diagnostic in &parsed.diagnostics {
            let span = diagnostic
                .labels
                .as_slice()
                .first()
                .map_or(Span::new(0_u32, readable_bytes), |label| {
                    Span::new(label.offset(), label.offset().saturating_add(label.len()))
                });
            let message = diagnostic.to_string();
            self.builder
                .diagnose(span.start.into(), span.end.into(), message.as_str().into());
        }
        if readable < length {
            self.builder.diagnose(readable, length, NOT_UTF8.into());
        }
    }
}
