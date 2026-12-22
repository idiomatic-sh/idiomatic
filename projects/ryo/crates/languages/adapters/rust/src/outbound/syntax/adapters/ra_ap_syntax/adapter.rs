//! Stream rust-analyzer events directly into the file writer bound for this visit.
use super::constants::RUST_SOURCE_WORD_COLUMNS;
use super::constants::{BOM, ENABLED_LEVELS, SILENT_LEVELS};
use super::passes::RustPassesReader;
use super::types::{GrammarHeader, GrammarParent};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::fields::types::SiblingContext;
use crate::domain::labels::types::{Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::{BASES, F32_SUFFIX, F64_SUFFIX};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::LexemeText;
use crate::domain::syntax::types::LiteralDecoder;
use crate::domain::syntax::types::{Directive, DirectiveName};
use ra_ap_parser::TopEntryPoint;
use ra_ap_parser::{LexedStr, Output, Step as ParserStep, StrStep};
use ra_ap_syntax::SyntaxKind;
use ra_ap_syntax::ast::{Attr, Expr, IntNumber};
use ra_ap_syntax::{NodeOrToken, WalkEvent};
use ryo_language::SyntaxAcceptance;
use ryo_language::SyntaxProperty;
use ryo_language::TokenDemand;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;

use super::passes::arguments::ArgumentExpansionServicePort;
use super::passes::writer::SourceStreamServicePort;
use super::schemas;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ra_ap_syntax::ast::LiteralKind;
use ra_ap_syntax::{AstNode as _, AstToken as _, Edition, SourceFile};
use ryo_language::ByteSpan;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::types::ValidatedSource;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::Disposition;
use ryo_language::{
    FileSummary, Instruments, NameText, PointName, TreeReadServicePort as TreeRead,
};

/// The `ra_ap_syntax` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxRaApSyntaxAdapter<I, D> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// The built-in macros whose arguments are never read again.
    opaque: OpaqueMacros<'static>,
    /// Canonical binary64 formatter selected for this worker.
    decoded: D,
}

impl<I: Instruments, D: Decoded> SyntaxRaApSyntaxAdapter<I, D> {
    /// The adapter, reading again the arguments of every macro call but those of the macros `opaque` names.
    pub(super) const fn new(opaque: OpaqueMacros<'static>, instruments: I, decoded: D) -> Self {
        Self {
            instruments,
            opaque,
            decoded,
        }
    }
}

impl<I, D> AsRef<SourceWords> for SyntaxRaApSyntaxAdapter<I, D> {
    fn as_ref(&self) -> &SourceWords {
        const COLUMNS: SourceWords = SourceWords::Declared {
            columns: RUST_SOURCE_WORD_COLUMNS,
        };
        &COLUMNS
    }
}

impl<I, D> SyntaxOutboundPort for SyntaxRaApSyntaxAdapter<I, D>
where
    I: Instruments,
    D: Send + Sync + 'static,
{
    type Native<'a, F: FieldsServicePort + 'a, V: SyntaxVisitServicePort + 'a> =
        GrammarSyntaxSessionService<'a, Self, F, V>;
    fn fact(&self, source: ByteSlice<'_>, property: SyntaxProperty) -> SyntaxValue {
        let Ok(text) = std::str::from_utf8(source.into()) else {
            return SyntaxValue::Absent;
        };
        catalog(text, property).unwrap_or(SyntaxValue::Absent)
    }
    fn directives(&self, source: ByteSlice<'_>, facts: &mut Vec<Directive>) {
        directives(source, facts);
    }
    fn string_decoder(&self) -> LiteralDecoder {
        schemas::string_value
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if ra_ap_syntax::utils::is_identifier(<&str>::from(*text), Edition::CURRENT) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}
impl<I: Instruments, D: Decoded + Send + Sync + 'static> SyntaxReadServicePort<I>
    for SyntaxRaApSyntaxAdapter<I, D>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> ParserScratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxRaApSyntaxReader<'a, Tree, I, D>;
}

/// Binds the parser and writer for one read.
pub(super) struct SyntaxRaApSyntaxReader<'a, Tree, I, D> {
    /// Consumed when the file is opened.
    worker: Option<&'a SyntaxRaApSyntaxAdapter<I, D>>,
    /// The caller's configured projection.
    writer: &'a mut Tree,
    /// Count published by this binding.
    scratch: &'a mut ParserScratch,
}
impl<'a, Tree, I, D>
    From<(
        &'a SyntaxRaApSyntaxAdapter<I, D>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxRaApSyntaxReader<'a, Tree, I, D>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxRaApSyntaxAdapter<I, D>,
            &'a mut Tree,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            worker: Some(worker),
            writer,
            scratch,
        }
    }
}

impl<Tree: TreeRead, I: Instruments, D: Decoded> BoundSyntaxServicePort
    for SyntaxRaApSyntaxReader<'_, Tree, I, D>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        // A second file needs a fresh writer. Reusing this binding would append a second root.
        let worker = self.worker.take().ok_or(WalkError::Library)?;
        let mark = worker.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRaApSyntaxAdapter.read)
        )));
        // Dispose the repaired source and all live syntax roots before publication.
        {
            self.scratch.pending.clear();
            self.scratch.boundaries.clear();
            let source = ValidatedSource::from(request.source);
            let repaired = schemas::repaired(&source, <&[u8]>::from(request.source).len());
            let whole = LexemeText(&repaired.0);
            let mut passes = <Self as ParserSession<I, Tree, D>>::Pass::from((
                &worker.instruments,
                &mut *self.writer,
                &worker.decoded,
                worker.opaque,
                &mut *self.scratch,
                request.fields,
            ));
            passes.stream_file(whole);
            passes.expand_arguments(whole)?;
            self.scratch
                .boundaries
                .sort_unstable_by_key(|boundary| boundary.parent);
        }
        worker.instruments.leave(mark, &[]);
        self.scratch.written = FileSummary::from(self.writer.as_ref()).elements;
        Ok(())
    }
}

/// Pass selection belongs to the parser factory.
pub(super) trait ParserSession<I, T, D> {
    /// A live visitor for one file, its syntax writer and its expansion queue.
    type Pass<'a>: From<(
            &'a I,
            &'a mut T,
            &'a D,
            OpaqueMacros<'static>,
            &'a mut ParserScratch,
            FieldRequest,
        )> + SourceStreamServicePort
        + ArgumentExpansionServicePort
    where
        Self: 'a,
        I: 'a,
        T: 'a,
        D: 'a;
}

impl<'a, I, T, D>
    From<(
        &'a I,
        &'a mut T,
        &'a D,
        OpaqueMacros<'static>,
        &'a mut ParserScratch,
        FieldRequest,
    )> for RustPassesReader<'a, I, T, D>
{
    fn from(
        (instruments, writer, decoded, opaque, scratch, fields): (
            &'a I,
            &'a mut T,
            &'a D,
            OpaqueMacros<'static>,
            &'a mut ParserScratch,
            FieldRequest,
        ),
    ) -> Self {
        Self {
            instruments,
            writer,
            decoded,
            opaque,
            scratch,
            fields,
        }
    }
}

/// Grammar session bound to an engine sink for a sequence of independent files.
pub(super) struct GrammarSyntaxSessionService<'a, I, F, S> {
    /// Selected parser instrumentation.
    parser: &'a I,
    /// Grammar field attribution.
    fields: &'a F,
    /// Borrowed visitor.
    sink: &'a mut S,
}

/// Header for productions whose fields are independent of right context.
fn empty_header() -> GrammarHeader {
    GrammarHeader {
        tag: 0_u16.into(),
        children: 0_u32.into(),
        boundary: None,
    }
}

/// Start a child list with independent grammar and delivery ordinals.
fn open_parent(element: Kind, header: GrammarHeader) -> GrammarParent {
    GrammarParent {
        kind: element,
        ordinal: 0_u32.into(),
        next: 0_u32.into(),
        prior: Precedence::Alone,
        trees: Precedence::Alone,
        header,
    }
}

impl<I, F: FieldsServicePort, S> GrammarSyntaxSessionService<'_, I, F, S> {
    /// Read only right-context facts from the parser's packed output. Neither trivia
    /// nor grammar events are copied. Float splits close the enclosing field accesses.
    fn headers(&self, output: &Output) -> Result<Vec<GrammarHeader>, WalkError> {
        let mut heads = Vec::new();
        let mut trace: Vec<Option<(SyntaxKind, usize)>> = Vec::new();
        for step in output.iter() {
            match step {
                ParserStep::Enter { kind } => {
                    if let Some(Some((_, index))) = trace.last() {
                        let parent: &mut GrammarHeader =
                            heads.get_mut(*index).ok_or(WalkError::Library)?;
                        parent.children = (u32::from(parent.children) + 1).into();
                    }
                    trace.push(schemas::contextual(kind).map(|production| {
                        let index = heads.len();
                        heads.push(empty_header());
                        (production, index)
                    }));
                }
                ParserStep::Token { kind, .. } => {
                    let Some(Some((production, index))) = trace.last().copied() else {
                        continue;
                    };
                    let head = heads.get_mut(index).ok_or(WalkError::Library)?;
                    if matches!(
                        (production, kind),
                        (SyntaxKind::IF_EXPR, SyntaxKind::ELSE_KW)
                            | (SyntaxKind::IMPL, SyntaxKind::FOR_KW)
                            | (
                                SyntaxKind::RANGE_EXPR | SyntaxKind::RANGE_PAT,
                                SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                            )
                    ) {
                        head.boundary = Some(head.children);
                    }
                    let token = schemas::kind_of(kind);
                    if self.fields.token_role(schemas::kind_of(production), token) == Field::Op {
                        head.tag = syntax_types::kind_bits(token);
                    }
                }
                ParserStep::Exit => {
                    let _closed = trace.pop();
                }
                ParserStep::FloatSplit { ends_in_dot } => {
                    let _first = trace.pop();
                    if !ends_in_dot {
                        let _second = trace.pop();
                    }
                }
                ParserStep::Error { .. } => {}
            }
        }
        Ok(heads)
    }

    /// Consume one grammar child and retain its contribution to subsequent roles.
    fn child_context(parent: &mut GrammarParent, element: Kind) -> SiblingContext {
        let ordinal = u32::from(parent.next);
        let context = SiblingContext {
            prior: parent.prior,
            trees: parent.trees,
            closing: if ordinal + 1 == u32::from(parent.header.children) {
                Closing::Last
            } else {
                Closing::NotLast
            },
            separator: parent.header.boundary.map(|position| {
                if ordinal < u32::from(position) {
                    Following::Before
                } else {
                    Following::After
                }
            }),
        };
        parent.next = (ordinal + 1).into();
        if element != Kind::Node(Node::Attr) {
            parent.prior = Precedence::Preceded;
        }
        if element == Kind::Node(Node::TokenTree) {
            parent.trees = Precedence::Preceded;
        }
        context
    }
}

/// Original input offset or preorder position.
type Boundary = u32;
impl<I: Instruments, D> SyntaxRaApSyntaxAdapter<I, D> {
    /// Measure parser work independently of event delivery.
    fn parse_grammar(&self, lexed: &LexedStr<'_>) -> Output {
        self.instruments
            .measure(concat!(module_path!(), stringify!(.grammar)).into(), || {
                TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT))
            })
    }
}

impl<I, F: FieldsServicePort, S: SyntaxVisitServicePort> GrammarSyntaxSessionService<'_, I, F, S> {
    /// Keep ordinals independent of token subscriptions.
    fn deliver_token(
        &mut self,
        parent: &mut GrammarParent,
        kind: SyntaxKind,
        id: Boundary,
        start: Boundary,
        cursor: Boundary,
    ) {
        let token = schemas::kind_of(kind);
        let bits = syntax_types::kind_bits(token);
        if self.sink.token_demand(bits) == TokenDemand::WithTokens {
            let role = self.fields.token_role(parent.kind, token);
            self.sink.enter(SyntaxNode {
                id,
                kind: u32::from(u16::from(bits)),
                tag: 0,
                field: u32::from(u16::from(self.fields.field_bits(role))),
                ordinal: u32::from(parent.ordinal),
                start,
            });
            self.sink.leave(cursor);
        }
    }
}
impl<I: Instruments, D, F: FieldsServicePort, S: SyntaxVisitServicePort> SyntaxSessionServicePort
    for GrammarSyntaxSessionService<'_, SyntaxRaApSyntaxAdapter<I, D>, F, S>
{
    fn visit(
        &mut self,
        source: ByteSlice<'_>,
        demand: TokenDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let _span = self
            .parser
            .instruments
            .span(PointName::from(concat!(module_path!(), stringify!(.parse))));
        let bytes = <&[u8]>::from(source);
        let valid = ValidatedSource::from(source);
        let repaired = schemas::repaired(&valid, bytes.len());
        let text = repaired.0.strip_prefix(BOM).unwrap_or(&repaired.0);
        let bom =
            u32::try_from(repaired.0.len() - text.len()).map_err(|_error| WalkError::Library)?;
        let kit = &self.parser.instruments;
        let lexed = kit.measure(concat!(module_path!(), stringify!(.lex)).into(), || {
            LexedStr::new(Edition::CURRENT, text)
        });
        let output = self.parser.parse_grammar(&lexed);
        let heads = kit.measure(concat!(module_path!(), stringify!(.headers)).into(), || {
            self.headers(&output)
        })?;
        let mut ahead = heads.into_iter();
        let mut stack = Vec::<GrammarParent>::new();
        let mut cursor = 0_u32;
        let mut next = 0_u32;
        let mut recovered = lexed.errors().next().is_some();
        let mut deliver = |step: StrStep<'_>| -> Result<(), WalkError> {
            match step {
                StrStep::Enter { kind } => {
                    let element = schemas::kind_of(kind);
                    let header = if schemas::contextual(kind).is_some() {
                        ahead.next().ok_or(WalkError::Library)?
                    } else {
                        empty_header()
                    };
                    let mut node = SyntaxNode {
                        id: next,
                        kind: u32::from(u16::from(syntax_types::kind_bits(element))),
                        tag: u16::from(header.tag),
                        field: 0,
                        ordinal: 0,
                        start: cursor,
                    };
                    if let Some(parent) = stack.last_mut() {
                        node.ordinal = u32::from(parent.ordinal);
                        parent.ordinal = (node.ordinal + 1).into();
                        node.field = u32::from(u16::from(self.fields.role(
                            parent.kind,
                            element,
                            Self::child_context(parent, element),
                        )));
                    } else {
                        cursor = bom;
                    }
                    self.sink.enter(node);
                    stack.push(open_parent(element, header));
                    next = next.checked_add(1).ok_or(WalkError::Library)?;
                }
                StrStep::Exit => {
                    let _parent = stack.pop().ok_or(WalkError::Library)?;
                    self.sink.leave(cursor);
                }
                StrStep::Token {
                    text: spelling,
                    kind,
                } => {
                    let start = cursor;
                    cursor = cursor
                        .checked_add(
                            u32::try_from(spelling.len()).map_err(|_error| WalkError::Library)?,
                        )
                        .ok_or(WalkError::Library)?;
                    let parent = stack.last_mut().ok_or(WalkError::Library)?;
                    if demand == TokenDemand::WithTokens {
                        self.deliver_token(parent, kind, next, start, cursor);
                    }
                    parent.ordinal = (u32::from(parent.ordinal) + 1).into();
                    next = next.checked_add(1).ok_or(WalkError::Library)?;
                }
                StrStep::Error { .. } => recovered = true,
            }
            Ok(())
        };
        let mut status = Ok(());
        let whole = lexed.intersperse_trivia(&output, &mut |step| {
            if status.is_ok() {
                status = deliver(step);
            }
        });
        status?;
        if !whole || !stack.is_empty() || ahead.len() != 0 {
            return Err(WalkError::Library);
        }
        Ok(if recovered {
            SyntaxAcceptance::Rejected
        } else {
            SyntaxAcceptance::Accepted
        })
    }
}

impl<'a, P, F, S> From<(&'a P, &'a F, &'a mut S)> for GrammarSyntaxSessionService<'a, P, F, S> {
    fn from((parser, fields, sink): (&'a P, &'a F, &'a mut S)) -> Self {
        Self {
            parser,
            fields,
            sink,
        }
    }
}

/// Extract only paths in a parsed level attribute. Nested arguments and reasons
/// are separate token trees or literals, never directive text.
fn directives(source: ByteSlice<'_>, result: &mut Vec<Directive>) {
    result.clear();
    let Ok(input) = std::str::from_utf8(source.into()) else {
        return;
    };
    let text = input.strip_prefix(BOM).unwrap_or(input);
    let base = u32::from(input.len() != text.len()) * 3;
    let root = SourceFile::parse(text, Edition::CURRENT).tree();
    for attr in root.syntax().descendants().filter_map(Attr::cast) {
        let Some((name, args)) = attr.as_simple_call() else {
            continue;
        };
        let effect = if SILENT_LEVELS.contains(&name.as_str()) {
            Disposition::Suppress
        } else if ENABLED_LEVELS.contains(&name.as_str()) {
            Disposition::Publish
        } else {
            continue;
        };
        let Some(parent) = attr.syntax().parent() else {
            continue;
        };
        let range = parent.text_range();
        let span = ByteSpan {
            start: (base + u32::from(range.start())).into(),
            end: (base + u32::from(range.end())).into(),
        };
        let mut path = String::new();
        for item in args.syntax().children_with_tokens() {
            if item.kind().is_trivia() || item.kind() == SyntaxKind::L_PAREN {
                continue;
            }
            if matches!(item.kind(), SyntaxKind::COMMA | SyntaxKind::R_PAREN) {
                if !path.is_empty() {
                    result.push(Directive {
                        span,
                        name: DirectiveName(std::mem::take(&mut path)),
                        effect,
                    });
                }
            } else if matches!(
                item.kind(),
                SyntaxKind::IDENT | SyntaxKind::COLON | SyntaxKind::COLON2
            ) {
                path.push_str(&item.to_string());
            } else {
                break;
            }
        }
    }
}

/// Encoded shape of a captured expression.
type ExpressionKey = String;
/// UTF-8 spelling of a captured production.
type Spelling = str;

/// Normalize token boundaries, integer magnitudes and transparent grouping.
fn expression_key(expr: &Expr) -> ExpressionKey {
    let mut key = String::new();
    for event in expr.syntax().preorder_with_tokens() {
        let token = match event {
            WalkEvent::Enter(NodeOrToken::Node(node)) => {
                if node.kind() != SyntaxKind::PAREN_EXPR {
                    key.push('(');
                }
                continue;
            }
            WalkEvent::Leave(NodeOrToken::Node(node)) => {
                if node.kind() != SyntaxKind::PAREN_EXPR {
                    key.push(')');
                }
                continue;
            }
            WalkEvent::Enter(NodeOrToken::Token(token)) => token,
            WalkEvent::Leave(NodeOrToken::Token(_)) => continue,
        };
        if token.kind().is_trivia()
            || (matches!(token.kind(), SyntaxKind::L_PAREN | SyntaxKind::R_PAREN)
                && token
                    .parent()
                    .is_some_and(|node| node.kind() == SyntaxKind::PAREN_EXPR))
        {
            continue;
        }
        if let Some(number) = IntNumber::cast(token.clone())
            && let Ok(value) = number.value()
        {
            key.push_str(&value.to_string());
            if let Some(suffix) = number.suffix() {
                key.push_str(suffix);
            }
        } else {
            key.push_str(token.text());
        }
        key.push('\0');
    }
    key
}

/// Project only the requested property of the successful binding.
fn catalog(text: &Spelling, property: SyntaxProperty) -> Option<SyntaxValue> {
    let flag = |value| SyntaxValue::Number(if value { 1_i64.into() } else { 0_i64.into() });
    if matches!(
        property,
        SyntaxProperty::DecorationTarget | SyntaxProperty::DecorationArguments
    ) {
        let root = SourceFile::parse(text, Edition::CURRENT).tree();
        let attr = root.syntax().descendants().find_map(Attr::cast)?;
        return Some(SyntaxValue::Text(
            if property == SyntaxProperty::DecorationTarget {
                attr.path()?.to_string()
            } else {
                attr.as_simple_call()?.1.to_string()
            },
        ));
    }
    let parsed = Expr::parse(text, Edition::CURRENT);
    if !parsed.errors().is_empty() {
        return None;
    }
    let expr = Expr::cast(parsed.syntax_node())?;
    if property == SyntaxProperty::ExpressionKey {
        return Some(SyntaxValue::Text(expression_key(&expr)));
    }
    if property == SyntaxProperty::ExpressionPure {
        return Some(flag(!expr.syntax().descendants().any(|node| {
            matches!(
                node.kind(),
                SyntaxKind::CALL_EXPR
                    | SyntaxKind::METHOD_CALL_EXPR
                    | SyntaxKind::MACRO_EXPR
                    | SyntaxKind::MACRO_CALL
                    | SyntaxKind::CLOSURE_EXPR
                    | SyntaxKind::TRY_EXPR
                    | SyntaxKind::AWAIT_EXPR
            )
        })));
    }
    let Expr::Literal(literal) = expr else {
        return None;
    };
    literal_property(text, property, &literal.kind())
}

/// Decode literal components using the grammar's own token boundaries.
fn literal_property(
    text: &Spelling,
    property: SyntaxProperty,
    kind: &LiteralKind,
) -> Option<SyntaxValue> {
    let flag = |value| SyntaxValue::Number(if value { 1_i64.into() } else { 0_i64.into() });
    let (radix, digits, suffix, float) = match kind {
        LiteralKind::String(string) => {
            return Some(match property {
                SyntaxProperty::StringDecoded => {
                    let Ok(decoded) = string.value() else {
                        return None;
                    };
                    SyntaxValue::Text(decoded.into_owned())
                }
                SyntaxProperty::StringRaw => flag(text.starts_with('r')),
                SyntaxProperty::StringEscaped => {
                    flag(!text.starts_with('r') && text.contains('\\'))
                }
                SyntaxProperty::ExpressionKey
                | SyntaxProperty::ExpressionPure
                | SyntaxProperty::NumericRadix
                | SyntaxProperty::NumericValue
                | SyntaxProperty::NumericDigits
                | SyntaxProperty::NumericSuffix
                | SyntaxProperty::NumericFloat
                | SyntaxProperty::NumericWidth
                | SyntaxProperty::DecorationTarget
                | SyntaxProperty::DecorationArguments => return None,
            });
        }
        LiteralKind::IntNumber(number) => {
            if property == SyntaxProperty::NumericValue {
                let Ok(value) = number.value() else {
                    return None;
                };
                let Ok(integer) = i64::try_from(value) else {
                    return None;
                };
                return Some(SyntaxValue::Number(integer.into()));
            }
            let (prefix, digits, suffix) = number.split_into_parts();
            let radix = if prefix.is_empty() {
                10_i64
            } else {
                i64::from(BASES.iter().find(|(base, _)| *base == prefix)?.1)
            };
            (
                radix,
                digits,
                suffix,
                matches!(suffix, F32_SUFFIX | F64_SUFFIX),
            )
        }
        LiteralKind::FloatNumber(number) => {
            let (digits, suffix) = number.split_into_parts();
            (10, digits, suffix, true)
        }
        LiteralKind::ByteString(_)
        | LiteralKind::CString(_)
        | LiteralKind::Char(_)
        | LiteralKind::Byte(_)
        | LiteralKind::Bool(_) => return None,
    };
    Some(match property {
        SyntaxProperty::NumericDigits => SyntaxValue::Text(digits.to_owned()),
        SyntaxProperty::NumericSuffix => SyntaxValue::Text(suffix.to_owned()),
        SyntaxProperty::NumericRadix => SyntaxValue::Number(radix.into()),
        SyntaxProperty::NumericFloat => flag(float),
        SyntaxProperty::NumericWidth => {
            let Ok(width) = suffix.get(1..)?.parse::<i64>() else {
                return None;
            };
            SyntaxValue::Number(width.into())
        }
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericValue
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments => return None,
    })
}
