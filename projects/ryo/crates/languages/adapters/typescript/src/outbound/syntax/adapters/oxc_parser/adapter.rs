//! Project the live Oxc program into the supplied numbered writer.
use super::constants::{
    ALLOCATOR_RETAIN_BYTES, ARENA_RETAIN_ITEMS, NOT_UTF8, TYPESCRIPT_SOURCE_WORD_COLUMNS,
};
use super::passes::context::ContextServicePort as _;
use super::passes::flow::OxcGraphCollectionServicePort as _;
use super::passes::patterns::PatternCollectionServicePort as _;
use super::passes::projection::TokenProjectionServicePort as _;
use super::passes::semantics::SemanticFactsServicePort as _;
use super::passes::stream::StreamServicePort as _;
use super::passes::writer::SiblingFieldsServicePort as _;
use super::passes::{ExpressionEffect, SyntaxOxcWriterReader};
use super::schemas;
use super::types::{LiveProgram, OxcBuffers};
use super::types::{NodeProjection, Production};
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::file_view::types::{ParserScratch, PatternFacts, SemanticFacts, WalkBuffers};
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::types::ParserRoles;
use oxc_span::SourceType;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::FileFacts;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

use crate::domain::syntax::types::{Dialect, ScriptPath};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use oxc_allocator::Allocator;
use oxc_ast_visit::Visit;
use oxc_parser::config::RuntimeParserConfig;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::SemanticBuilder;
use oxc_span::Span;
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
use ryo_language::connection::types::{FieldRequest, FillDemand, WalkRequest};
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{ByteSpan, FileColumns};
use ryo_language::{TreeLookupServicePort as Lookup, author::types::ValidatedSource};

use super::passes::ExpressionKeyServicePort;
use crate::domain::syntax::types::WrittenDigits;
use core::mem;
use oxc_ast::ast::Expression;
use oxc_span::GetSpan as _;
use oxc_syntax::number::{BigintBase, NumberBase};
use ryo_language::Flag;
use ryo_language::author::concepts::decoded::types::FloatBits;
/// Integer catalog value.
type Magnitude = i64;
/// Source spelling for a captured expression.
type SourceText = str;

/// The Oxc syntax adapter.
pub(super) struct SyntaxOxcParserAdapter<I, T, F, R, D, H> {
    /// Selected number formatter shared with the syntax reader.
    decoder: D,
    /// Worker-bound child role classifier.
    roles: R,
    /// Resolves placed child ordinals during streaming.
    holding: H,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Supplies the script text for regular-expression parsing.
    source: T,
    /// Reads canonical decoded spellings for pattern carriers.
    lookup: F,
}

impl<I, T, F, R, D, H> SyntaxOxcParserAdapter<I, T, F, R, D, H> {
    /// Bind the services selected by the worker.
    pub(super) fn new(
        instruments: I,
        decoder: D,
        roles: ParserRoles<R, H>,
        source: T,
        lookup: F,
    ) -> Self {
        Self {
            decoder,
            roles: roles.numbered,
            holding: roles.holding,
            instruments,
            source,
            lookup,
        }
    }
}

/// The parser factory selects the borrowed analysis and pattern passes.
pub(super) trait OxcPassSession<I, T, F> {
    /// Decoder of a captured expression.
    type Expression<'a>;
    /// Read facts using the worker's observer, source reader and dictionary.
    type Pass<'a>: From<(&'a I, &'a T, &'a F)>
    where
        Self: 'a,
        I: 'a,
        T: 'a,
        F: 'a;
}

/// Parser-local traversals selected by the adapter factory.
pub(super) trait NativeSession {
    /// Arena-borrowed pass for events and contextual answers.
    type Reader<'a, 'ast, I: 'a, V: 'a, H: 'a>
    where
        'ast: 'a;
}

/// The parser factory binds the visitor for one live program.
pub(super) trait OxcWriterSession<I, R, D, Tree> {
    /// The writer borrow ends before the Oxc arena is released.
    type Writer<'a, 'ast>: From<(
        &'a I,
        &'a R,
        &'a D,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
        &'a ParserReturn<'ast>,
        WalkRequest<'ast>,
        NameText<'ast>,
        TokenDemand,
    )>
    where
        Self: 'a,
        I: 'a,
        R: 'a,
        D: 'a,
        Tree: 'a,
        'ast: 'a;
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
    H: FieldHoldingServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> SyntaxReadServicePort<I> for SyntaxOxcParserAdapter<I, T, F, R, D, H>
{
    type Scratch = ParserScratch<OxcBuffers>;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxOxcParserReader<'a, Tree, I, T, F, R, D, H>;
}

/// A single visit to a file using the worker's parser storage.
pub(super) struct SyntaxOxcParserReader<'a, Tree, I, T, F, R, D, H> {
    /// Parser and instruments selected by the worker.
    parser: &'a SyntaxOxcParserAdapter<I, T, F, R, D, H>,
    /// The walk resolves the grammar for the current file before reading.
    dialect: DialectSelection,
    /// Numbered syntax output.
    builder: &'a mut Tree,
    /// Storage retained across visits.
    buffers: &'a mut ParserScratch<OxcBuffers>,
}

impl<'a, Tree, I, T, F, R, D, H>
    From<(
        &'a SyntaxOxcParserAdapter<I, T, F, R, D, H>,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
    )> for SyntaxOxcParserReader<'a, Tree, I, T, F, R, D, H>
{
    fn from(
        (parser, builder, buffers): (
            &'a SyntaxOxcParserAdapter<I, T, F, R, D, H>,
            &'a mut Tree,
            &'a mut ParserScratch<OxcBuffers>,
        ),
    ) -> Self {
        Self {
            parser,
            dialect: DialectSelection::FromPath,
            builder,
            buffers,
        }
    }
}

impl<'a, Tree, I, T, F, R, D, H>
    From<(
        &'a SyntaxOxcParserAdapter<I, T, F, R, D, H>,
        &'a mut Tree,
        &'a mut ParserScratch<OxcBuffers>,
        Dialect,
    )> for SyntaxOxcParserReader<'a, Tree, I, T, F, R, D, H>
{
    fn from(
        (parser, builder, buffers, dialect): (
            &'a SyntaxOxcParserAdapter<I, T, F, R, D, H>,
            &'a mut Tree,
            &'a mut ParserScratch<OxcBuffers>,
            Dialect,
        ),
    ) -> Self {
        Self {
            parser,
            dialect: DialectSelection::Fixed(dialect),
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
    H: FieldHoldingServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> BoundSyntaxServicePort for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D, H>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let dialect = match self.dialect {
            DialectSelection::Fixed(dialect) => dialect,
            DialectSelection::FromPath => {
                Option::from(ScriptPath(request.path)).ok_or(WalkError::Unsupported)?
            }
        };
        let source_type = schemas::source_type_of(dialect)?;
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcParserAdapter.read)
        )));

        let parser = self.parser;
        let writer = &mut *self.builder;
        let demand = writer.token_demand();
        writer.defer_tokens();
        let source = ValidatedSource::from(request.source);
        let prefix = <&str>::from(&source);
        let projection = &mut self.buffers.projection;
        release(projection);
        let allocator = mem::take(&mut projection.allocator);
        // A lone unfinished template has no complete lexemes. Oxc stops at
        // Undetermined and its token collector requires a final EOF token.
        // Keep the parser diagnostic and project the unlexed gap normally.
        let collect = demand == TokenDemand::WithTokens
            && lexical_demand(prefix.into()) == TokenDemand::WithTokens;
        let parsed = Parser::new(&allocator, prefix, source_type)
            .with_options(schemas::parse_options())
            .with_config(RuntimeParserConfig::new(collect))
            .parse();
        let mut walk = <Self as OxcWriterSession<I, R, D, Tree>>::Writer::from((
            &parser.instruments,
            &parser.roles,
            &parser.decoder,
            writer,
            &mut *self.buffers,
            &parsed,
            *request,
            prefix.into(),
            demand,
        ));
        walk.clear();
        walk.report_parser_diagnostics(
            &parsed,
            u32::try_from(prefix.len()).unwrap_or(u32::MAX).into(),
            walk.length,
        );
        let nodes = parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcParserAdapter.write_nodes)
        )));
        walk.visit_program(&parsed.program);
        parser.instruments.leave(nodes, &[]);
        if demand == TokenDemand::WithTokens {
            walk.project_tokens(&parsed);
        }
        if request.fields == FieldRequest::Wanted {
            walk.classify(prefix.into());
        }
        parser.instruments.leave(mark, &[]);
        if request.fills == FillDemand::Wanted {
            let program = LiveProgram {
                program: &parsed.program,
                native: walk.native,
                positions: &mut walk.projection.positions,
            };
            parser.analyze_program(program, walk.buffers);
        }
        drop(parsed);
        self.buffers.projection.allocator = allocator;
        release(&mut self.buffers.projection);
        Ok(())
    }
}

impl<I: Instruments, T, F, R, D, H> SyntaxOxcParserAdapter<I, T, F, R, D, H> {
    /// Resolve the writer positions after Oxc assigns semantic IDs.
    fn analyze_program(&self, live: LiveProgram<'_>, buffers: &mut WalkBuffers) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcParserAdapter.analyze)
        )));
        let analysis = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(true)
            .with_cfg(true)
            .build(live.program);
        self.instruments.leave(mark, &[]);
        let positions = live.positions;
        positions.resize(analysis.semantic.nodes().len(), NodeProjection::Omitted);
        for (index, kind) in live.native.into_iter().enumerate() {
            if let Production::Native(kind) = kind
                && let Some(slot) = positions.get_mut(kind.node_id().index())
            {
                *slot = NodeProjection::Written(Position::from(
                    u32::try_from(index).unwrap_or(u32::MAX),
                ));
            }
        }
        let pass = <Self as OxcPassSession<I, T, F>>::Pass::from((
            &self.instruments,
            &self.source,
            &self.lookup,
        ));
        pass.semantic_facts(&analysis, positions, &mut buffers.semantics);
        pass.project_graph(&analysis.semantic, positions, &mut buffers.flow);
    }
}

/// Skip collection when the first template chunk has no closing delimiter.
fn lexical_demand(source: NameText<'_>) -> TokenDemand {
    let Some(chunk) = <&str>::from(source)
        .trim_start_matches(|character| char::is_whitespace(character) || character == '\u{feff}')
        .strip_prefix('`')
    else {
        return TokenDemand::WithTokens;
    };
    let mut bytes = chunk.bytes().peekable();
    while let Some(byte) = bytes.next() {
        if byte == b'\\' {
            let _escaped = bytes.next();
            continue;
        }
        if byte == b'`' || (byte == b'$' && bytes.peek() == Some(&b'{')) {
            return TokenDemand::WithTokens;
        }
    }
    TokenDemand::NodesOnly
}

impl<I, T, F, R, D: Decoded, H> SyntaxOxcParserAdapter<I, T, F, R, D, H> {
    /// A spelling is decoded only on a miss in the engine's candidate fact cache.
    fn spelling<'a, Reader>(
        &self,
        arena: &'a Allocator,
        file: NameText<'_>,
        source: ByteSlice<'a>,
        property: SyntaxProperty,
    ) -> SyntaxValue
    where
        Reader: Visit<'a> + From<&'a str> + ExpressionKeyServicePort,
    {
        let Ok(source) = str::from_utf8(source.into()) else {
            return SyntaxValue::Absent;
        };
        let Ok(expression) = parse_spelling(arena, file, source) else {
            return SyntaxValue::Absent;
        };
        if matches!(
            property,
            SyntaxProperty::ExpressionKey | SyntaxProperty::ExpressionPure
        ) {
            let mut key = Reader::from(source);
            key.visit_expression(&expression);
            if property == SyntaxProperty::ExpressionPure {
                return SyntaxValue::Number(
                    i64::from(key.effect() == ExpressionEffect::Pure).into(),
                );
            }
            return SyntaxValue::Expression(key.finish());
        }
        let number = |value: Magnitude| SyntaxValue::Number(value.into());
        match (expression, property) {
            (Expression::Identifier(it), SyntaxProperty::StaticName) => {
                SyntaxValue::Text(it.name.to_string())
            }
            (Expression::NumericLiteral(it), SyntaxProperty::StaticName) => {
                SyntaxValue::Text(it.value.to_string())
            }
            (Expression::BigIntLiteral(it), SyntaxProperty::StaticName) => {
                SyntaxValue::Text(it.value.to_string())
            }
            (
                Expression::BooleanLiteral(_)
                | Expression::NullLiteral(_)
                | Expression::RegExpLiteral(_),
                SyntaxProperty::StaticName,
            ) => SyntaxValue::Text(source.to_owned()),
            (Expression::NumericLiteral(it), SyntaxProperty::NumericExact) => {
                let digits = WrittenDigits::from(NameText::from(source));
                let exact = Option::<NameText<'_>>::from(&digits).is_some_and(|text| {
                    self.decoder
                        .exact_digits(text, FloatBits::from(it.value.to_bits()))
                        == Flag::Raised
                });
                number(i64::from(exact))
            }
            (Expression::NumericLiteral(it), SyntaxProperty::NumericRadix) => {
                number(match it.base {
                    NumberBase::Decimal | NumberBase::Float => 10,
                    NumberBase::Binary => 2,
                    NumberBase::Octal => 8,
                    NumberBase::Hex => 16,
                })
            }
            (Expression::NumericLiteral(it), SyntaxProperty::NumericValue) => it
                .value
                .to_string()
                .parse::<i64>()
                .map_or(SyntaxValue::Absent, number),
            (Expression::NumericLiteral(_), SyntaxProperty::NumericWidth) => number(64),
            (Expression::BigIntLiteral(it), SyntaxProperty::NumericRadix) => {
                number(match it.base {
                    BigintBase::Decimal => 10,
                    BigintBase::Binary => 2,
                    BigintBase::Octal => 8,
                    BigintBase::Hex => 16,
                })
            }
            (Expression::BigIntLiteral(it), SyntaxProperty::NumericValue) => {
                it.value.parse::<i64>().map_or(SyntaxValue::Absent, number)
            }
            (
                Expression::StringLiteral(it),
                SyntaxProperty::StringDecoded | SyntaxProperty::StaticName,
            ) => SyntaxValue::Text(it.value.to_string()),
            (
                Expression::TemplateLiteral(it),
                SyntaxProperty::StringDecoded | SyntaxProperty::StaticName,
            ) if it.is_no_substitution_template() => it
                .quasis
                .first()
                .and_then(|it| it.value.cooked)
                .map_or(SyntaxValue::Absent, |value| {
                    SyntaxValue::Text(value.to_string())
                }),
            (Expression::StringLiteral(_), SyntaxProperty::StringEscaped) => {
                number(i64::from(source.contains('\\')))
            }
            (Expression::TemplateLiteral(it), SyntaxProperty::StringEscaped)
                if it.is_no_substitution_template() =>
            {
                number(i64::from(source.contains('\\')))
            }
            (_, _) => SyntaxValue::Absent,
        }
    }
}
/// Release unusually large retained chunks after Oxc has discarded older ones.
fn reset(arena: &mut Allocator) {
    arena.reset();
    if arena.capacity() > ALLOCATOR_RETAIN_BYTES {
        *arena = Allocator::default();
    }
}

/// Clear visit data and cap retained parser allocations.
fn release(buffers: &mut OxcBuffers) {
    reset(&mut buffers.allocator);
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
    H: FieldHoldingServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Lookup,
> SyntaxOutboundPort for SyntaxOxcParserAdapter<I, T, F, R, D, H>
{
    type Native<'a, V: SyntaxVisitServicePort + 'a> = NativeSyntaxSessionService<'a, Self, V>;
    fn fact(
        &self,
        storage: &mut Self::Projection,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(.), stringify!(fact)).into(),
            || {
                let arena = &mut storage.allocator;
                let value = self.spelling::<<Self as OxcPassSession<I, T, F>>::Expression<'_>>(
                    arena, file, source, property,
                );
                reset(arena);
                value
            },
        )
    }
    type Projection = OxcBuffers;
    type Script<'a, Tree: TreeRead> = SyntaxOxcParserReader<'a, Tree, I, T, F, R, D, H>;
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
        <Self as OxcPassSession<I, T, F>>::Pass::from((
            &self.instruments,
            &self.source,
            &self.lookup,
        ))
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

/// One native visit on the registered worker.
pub(super) struct NativeSyntaxSessionService<'a, W, V> {
    /// Borrowed parser scratch.
    storage: &'a mut OxcBuffers,
    /// Worker supplying the bound grammar and instruments.
    worker: &'a W,
    /// Matcher bound for the duration of the source borrow.
    sink: &'a mut V,
}
impl<'a, W, V> From<(&'a W, &'a mut V, &'a mut OxcBuffers)>
    for NativeSyntaxSessionService<'a, W, V>
{
    fn from((worker, sink, storage): (&'a W, &'a mut V, &'a mut OxcBuffers)) -> Self {
        Self {
            storage,
            worker,
            sink,
        }
    }
}
impl<I: Instruments, T, F, R, D, H: FieldHoldingServicePort, V: SyntaxVisitServicePort>
    SyntaxSessionServicePort
    for NativeSyntaxSessionService<'_, SyntaxOxcParserAdapter<I, T, F, R, D, H>, V>
{
    fn visit(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let source = str::from_utf8(source.into()).map_err(|_error| WalkError::Rejected)?;
        let dialect = source_type(file)?;
        let storage = &mut self.storage.allocator;
        let result = (|| {
            let arena = &*storage;
            let instruments = &self.worker.instruments;

            let tokens = demand == TokenDemand::WithTokens;
            if tokens && lexical_demand(source.into()) == TokenDemand::NodesOnly {
                return Err(WalkError::Rejected);
            }
            let parsed = instruments.measure_leaf(
                concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
                || {
                    Parser::new(arena, source, dialect)
                        .with_options(schemas::parse_options())
                        .with_config(RuntimeParserConfig::new(tokens))
                        .parse()
                },
            );
            if parsed.panicked || !parsed.diagnostics.is_empty() {
                facts.diagnostics.extend(
                    parsed
                        .diagnostics
                        .iter()
                        .filter_map(|issue| issue.labels.as_slice().first())
                        .map(|label| ByteSpan {
                            start: label.offset().into(),
                            end: label.offset().saturating_add(label.len()).into(),
                        }),
                );
                return Err(WalkError::Rejected);
            }
            let mut reader = <Self as NativeSession>::Reader::from((
                instruments,
                &parsed,
                arena,
                &mut *self.sink,
                &self.worker.holding,
            ));
            reader.stream(demand)?;
            let comments = reader.sink.requests(&mut facts.requests)?;
            reader.resolve(facts, comments)?;
            Ok(SyntaxAcceptance::Accepted)
        })();
        reset(storage);
        result
    }
}

/// Resolve the same grammar for whole files and their captured spellings.
fn source_type(file: NameText<'_>) -> Result<SourceType, WalkError> {
    let dialect =
        SourceType::from_path(<&str>::from(file)).map_err(|_error| WalkError::Unsupported)?;
    Ok(if dialect.is_typescript() {
        dialect
    } else {
        dialect.with_jsx(true)
    })
}

/// Parse a complete captured expression.
fn parse_spelling<'a>(
    arena: &'a Allocator,
    file: NameText<'_>,
    source: &'a SourceText,
) -> Result<Expression<'a>, WalkError> {
    let Ok(dialect) = source_type(file) else {
        return Err(WalkError::Rejected);
    };
    let Ok(expression) = Parser::new(arena, source, dialect)
        .with_options(schemas::parse_options())
        .parse_expression()
    else {
        return Err(WalkError::Rejected);
    };
    (expression.span().source_text(source) == source)
        .then_some(expression)
        .ok_or(WalkError::Rejected)
}

/// Source of the syntax dialect.
enum DialectSelection {
    /// Derive the language mode from the request path.
    FromPath,
    /// Use the dialect selected by the caller.
    Fixed(Dialect),
}
