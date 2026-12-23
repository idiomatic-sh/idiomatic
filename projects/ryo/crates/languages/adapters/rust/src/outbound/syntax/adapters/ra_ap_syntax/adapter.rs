//! Stream rust-analyzer events directly into the file writer bound for this visit.
use super::constants::{BOM, CONTEXTUAL, RUST_SOURCE_WORD_COLUMNS};
use super::passes::RustPassesReader;
use super::types::{
    FieldDemand, GrammarHeader, GrammarParent, GrammarPosition, GrammarScratch, HeaderIndex,
};
use crate::domain::fact_extraction::constants::RAW_PREFIX;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Directive, Kind, LexemeText, LiteralDecoder};
use ra_ap_parser::{LexedStr, Output, Step as ParserStep, StrStep, TopEntryPoint};
use ra_ap_syntax::SyntaxKind;
use ra_ap_syntax::ast::{Attr, Expr, Meta, String as StringToken, TokenTree};
use ra_ap_syntax::{AstToken as _, NodeOrToken, SyntaxElement, TextRange};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CommentDemand, FileFacts, ScopedAnnotation, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode, VisitDecision};
use ryo_language::{SyntaxAcceptance, SyntaxProperty, TokenDemand};

use super::passes::arguments::ArgumentExpansionServicePort;
use super::passes::writer::{self, SourceStreamServicePort};
use super::schemas;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ra_ap_syntax::{AstNode as _, Edition, SourceFile};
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
    pub(super) fn new(opaque: OpaqueMacros<'static>, instruments: I, decoded: D) -> Self {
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
    fn fact(
        &self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        if file.0.as_bytes().contains(&0) {
            return SyntaxValue::Absent;
        }
        let Ok(text) = std::str::from_utf8(source.into()) else {
            return SyntaxValue::Absent;
        };
        catalog(LexemeText(text), property).unwrap_or(SyntaxValue::Absent)
    }
    fn directives(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    ) {
        writer::directives(source, annotations, facts);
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
        kinds: ChildKinds(u64::MAX),
        tag: 0_u16.into(),
        children: 0_u32.into(),
        boundary: None,
    }
}

/// Original input offset or preorder position.
type Boundary = u32;
impl<I: Instruments, D> SyntaxRaApSyntaxAdapter<I, D> {
    /// Acquire scratch only for transfer to or from this visit.
    fn parse_grammar(&self, lexed: &LexedStr<'_>) -> Output {
        self.instruments
            .measure(concat!(module_path!(), stringify!(.grammar)).into(), || {
                TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT))
            })
    }
}

impl<I, F: FieldsServicePort, S: SyntaxVisitServicePort> GrammarSyntaxSessionService<'_, I, F, S> {
    /// Select only productions requiring right context in this program.
    #[inline]
    fn contextual(&self, kind: SyntaxKind) -> Option<SyntaxKind> {
        let bits = syntax_types::kind_bits(schemas::kind_of(kind));
        // FloatSplit synthesizes name references outside the raw enter stream.
        (self.sink.wants_children(bits)
            && !matches!(kind, SyntaxKind::NAME_REF | SyntaxKind::ERROR)
            || CONTEXTUAL.contains(&kind)
                && (self.sink.wants_fields(bits) || self.sink.wants_tag(bits)))
        .then_some(kind)
    }
    /// Read only right-context facts from the parser's packed output. Neither trivia
    /// nor grammar events are copied. Float splits close the enclosing field accesses.
    fn headers(&self, output: &Output, scratch: &mut GrammarScratch) -> Result<(), WalkError> {
        let GrammarScratch { heads, trace, .. } = scratch;
        heads.clear();
        trace.clear();
        let bit = |kind| 1_u64 << (u16::from(syntax_types::kind_bits(schemas::kind_of(kind))) % 64);
        // Trivia is interspersed later and may attach to either adjacent production.
        let trivia = bit(SyntaxKind::WHITESPACE) | bit(SyntaxKind::COMMENT);
        let mut depth = 0_u32;
        for step in output.iter() {
            match step {
                ParserStep::Enter { kind } => {
                    if let Some(GrammarPosition {
                        depth: owner,
                        index,
                        ..
                    }) = trace.last()
                        && u32::from(*owner) == depth
                    {
                        let parent: &mut GrammarHeader =
                            heads.get_mut(index.0).ok_or(WalkError::Library)?;
                        parent.children = (u32::from(parent.children) + 1).into();
                        parent.kinds.0 |= bit(kind);
                    }
                    depth += 1;
                    if let Some(production) = self.contextual(kind) {
                        let index = heads.len();
                        heads.push(GrammarHeader {
                            kinds: ChildKinds(trivia),
                            ..empty_header()
                        });
                        trace.push(GrammarPosition {
                            depth: depth.into(),
                            production,
                            index: HeaderIndex(index),
                        });
                    }
                }
                ParserStep::Token { kind, .. } => {
                    let Some(GrammarPosition {
                        production,
                        index,
                        depth: owner,
                    }) = trace.last().copied()
                    else {
                        continue;
                    };
                    if u32::from(owner) != depth {
                        continue;
                    }
                    let head = heads.get_mut(index.0).ok_or(WalkError::Library)?;
                    head.kinds.0 |= bit(kind);
                    if !CONTEXTUAL.contains(&production) {
                        continue;
                    }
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
                    let role = schemas::kind_of(production);
                    if self.sink.wants_tag(syntax_types::kind_bits(role)) {
                        let token = schemas::kind_of(kind);
                        if self.fields.token_role(role, token) == Field::Op {
                            head.tag = syntax_types::kind_bits(token);
                        }
                    }
                }
                ParserStep::Exit | ParserStep::FloatSplit { .. } => {
                    let closes = if matches!(step, ParserStep::FloatSplit { ends_in_dot: false }) {
                        2
                    } else {
                        1
                    };
                    if matches!(step, ParserStep::FloatSplit { .. }) {
                        for position in trace.iter().rev().take(3) {
                            heads
                                .get_mut(position.index.0)
                                .ok_or(WalkError::Library)?
                                .kinds
                                .0 |= bit(SyntaxKind::NAME_REF) | bit(SyntaxKind::DOT);
                        }
                    }
                    depth = depth.checked_sub(closes).ok_or(WalkError::Library)?;
                    while trace
                        .last()
                        .is_some_and(|owner| u32::from(owner.depth) > depth)
                    {
                        let _closed = trace.pop();
                    }
                }
                ParserStep::Error { .. } => {}
            }
        }
        Ok(())
    }

    /// Advance the parent and deliver one production.
    #[inline]
    fn open(
        &mut self,
        stack: &mut Vec<GrammarParent>,
        element: Kind,
        header: GrammarHeader,
        id: Boundary,
        start: Boundary,
    ) -> VisitDecision {
        let bits = syntax_types::kind_bits(element);
        let decision = self.sink.begin_node(bits, header.kinds);
        let requested = decision == VisitDecision::Enter;
        let mut ordinal = 0;
        let mut significant = 0;
        let mut field = 0;
        if let Some(parent) = stack.last_mut() {
            ordinal = u32::from(parent.ordinal);
            significant = u32::from(parent.significant);
            parent.significant = (significant + 1).into();
            parent.ordinal = (ordinal + 1).into();
            if parent.fields == FieldDemand::Resolve {
                // Skipped siblings still determine the next field's position.
                let context = writer::child_context(parent, element);
                if requested {
                    field = u32::from(u16::from(self.fields.role(parent.kind, element, context)));
                }
            }
        }
        if requested {
            self.sink.enter(SyntaxNode {
                id,
                kind: u32::from(u16::from(bits)),
                tag: u16::from(header.tag),
                field,
                ordinal,
                trivia: false,
                significant,
                start,
            });
        }
        let fields = requested && self.sink.wants_fields(bits);
        // Retain the boundary of a skipped attribute for its owner's directives.
        stack.push(writer::open_parent(start.into(), element, header, fields));
        decision
    }
    /// Keep ordinals independent of token subscriptions.
    #[inline]
    fn deliver_token(
        &mut self,
        parent: &mut GrammarParent,
        kind: SyntaxKind,
        id: Boundary,
        start: Boundary,
        cursor: Boundary,
        demand: TokenDemand,
    ) {
        let ordinal = u32::from(parent.ordinal);
        let significant = u32::from(parent.significant);
        parent.ordinal = (ordinal + 1).into();
        parent.significant = (significant + u32::from(!kind.is_trivia())).into();
        if demand == TokenDemand::NodesOnly || self.sink.token_kinds() == ChildKinds(0) {
            return;
        }
        let token = schemas::kind_of(kind);
        let bits = syntax_types::kind_bits(token);
        if self.sink.token_demand(bits, start, cursor) == TokenDemand::WithTokens {
            let field = if parent.fields == FieldDemand::Resolve {
                u32::from(u16::from(
                    self.fields
                        .field_bits(self.fields.token_role(parent.kind, token)),
                ))
            } else {
                0
            };
            self.sink.visit_leaf(
                SyntaxNode {
                    id,
                    kind: u32::from(u16::from(bits)),
                    tag: 0,
                    field,
                    ordinal,
                    trivia: kind.is_trivia(),
                    significant,
                    start,
                },
                cursor,
            );
        }
    }
}
impl<I: Instruments, D, F: FieldsServicePort, S: SyntaxVisitServicePort> SyntaxSessionServicePort
    for GrammarSyntaxSessionService<'_, SyntaxRaApSyntaxAdapter<I, D>, F, S>
{
    fn visit(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        let kit = &self.parser.instruments;
        let span = kit.span(concat!(module_path!(), stringify!(.parse)).into());
        let bytes = <&[u8]>::from(source);
        let valid = ValidatedSource::from(source);
        let repaired = schemas::repaired(&valid, bytes.len());
        let text = repaired.0.strip_prefix(BOM).unwrap_or(&repaired.0);
        let bom =
            u32::try_from(repaired.0.len() - text.len()).map_err(|_error| WalkError::Library)?;
        let lexed = kit.measure(concat!(module_path!(), stringify!(.lex)).into(), || {
            LexedStr::new(Edition::CURRENT, text)
        });
        let output = self.parser.parse_grammar(&lexed);
        let mut scratch = GrammarScratch::default();
        kit.measure(concat!(module_path!(), stringify!(.headers)).into(), || {
            self.headers(&output, &mut scratch)
        })?;
        drop(span);
        let mut ahead = scratch.heads.iter().copied();
        let stack = &mut scratch.stack;
        let mut scopes = Vec::new();
        let mut cursor = 0_u32;
        let mut next = 0_u32;
        let mut skipped = 0_usize;
        let mut recovered = lexed.errors().next().is_some();
        let mut deliver = |step: StrStep<'_>| -> Result<(), WalkError> {
            match step {
                StrStep::Enter { kind } => {
                    let header = if self.contextual(kind).is_some() {
                        ahead.next().ok_or(WalkError::Library)?
                    } else {
                        empty_header()
                    };
                    if skipped != 0
                        || self.open(stack, schemas::kind_of(kind), header, next, cursor)
                            == VisitDecision::SkipSubtree
                    {
                        skipped += 1;
                    }
                    if next == 0 {
                        cursor = bom;
                    }
                    next = next.checked_add(1).ok_or(WalkError::Library)?;
                }
                StrStep::Exit => {
                    let visible = skipped == 0;
                    skipped = skipped.saturating_sub(1);
                    if skipped == 0 {
                        writer::close_scope(
                            stack,
                            &mut scopes,
                            &mut facts.annotations,
                            cursor.into(),
                        )?;
                        if visible {
                            self.sink.leave(cursor);
                        }
                    }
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
                    if skipped == 0 {
                        let parent = stack.last_mut().ok_or(WalkError::Library)?;
                        self.deliver_token(parent, kind, next, start, cursor, demand);
                    }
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
        if !whole || skipped != 0 || !stack.is_empty() || ahead.len() != 0 {
            return Err(WalkError::Library);
        }

        if !recovered && self.sink.requests(&mut facts.requests)? == CommentDemand::Requested {
            writer::comments(&lexed, bom, &mut facts.comments)?;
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

/// Normalized path key for an attribute member.
type DecorationKey = String;
/// UTF-8 spelling of a captured path.
type PathText = str;
/// Read a requested decoration or expression property.
fn catalog(input: LexemeText<'_>, property: SyntaxProperty) -> Option<SyntaxValue> {
    let text = input.0;
    if matches!(
        property,
        SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::DecorationArguments
    ) {
        let root = SourceFile::parse(text, Edition::CURRENT).tree();
        let attr = root.syntax().descendants().find_map(Attr::cast)?;
        if property == SyntaxProperty::DecorationItem {
            return decoration_items(&attr)
                .map(|items| SyntaxValue::Items(items.into_boxed_slice()));
        }
        return Some(SyntaxValue::Text(
            if property == SyntaxProperty::DecorationTarget {
                attr.path()?.to_string()
            } else {
                attr.as_simple_call()?.1.to_string()
            },
        ));
    }
    if property == SyntaxProperty::ExpressionKey {
        return writer::expression_key(input);
    }
    schemas::expression_property(input, property)
}
/// Canonical path spelling without trivia or identifier escaping.
fn path_key(parts: &[SyntaxElement]) -> Option<DecorationKey> {
    let mut key = String::new();
    let mut rest = parts;
    while let Some((part, tail)) = rest.split_first() {
        if !key.is_empty() || part.kind() == SyntaxKind::COLON {
            let [first, second, more @ ..] = rest else {
                return None;
            };
            if first.kind() != SyntaxKind::COLON
                || second.kind() != SyntaxKind::COLON
                || first.text_range().end() != second.text_range().start()
                || more.is_empty()
            {
                return None;
            }
            key.push(':');
            key.push(':');
            rest = more;
        } else {
            rest = tail;
            let word = part.as_token()?.text();
            key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
            continue;
        }
        let (name, suffix) = rest.split_first()?;
        let word = name.as_token()?.text();
        key.push_str(word.strip_prefix(RAW_PREFIX).unwrap_or(word));
        rest = suffix;
    }
    (!key.is_empty()).then_some(key)
}

/// Build the canonical key of a leaf, preserving decoded string contents.
fn leaf(
    mut key: DecorationKey,
    value: Option<&SyntaxElement>,
    range: TextRange,
) -> Option<SyntaxItem> {
    if let Some(value) = value {
        if !value.kind().is_literal()
            && !matches!(value.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW)
        {
            return None;
        }
        if let Some(string) = StringToken::cast(value.as_token()?.clone()) {
            key.push('=');
            let Ok(decoded) = string.value() else {
                return None;
            };
            key.push_str(&decoded);
        }
    }
    Some(SyntaxItem {
        key: SyntaxItemKey::Text(key.into_boxed_str()),
        span: ByteSpan {
            start: u32::from(range.start()).into(),
            end: u32::from(range.end()).into(),
        },
    })
}

/// Visit a comma-separated metadata list. Reject invalid lists atomically.
fn members(tree: &TokenTree, parent: &PathText, result: &mut Vec<SyntaxItem>) -> Option<()> {
    let children: Vec<_> = tree
        .syntax()
        .children_with_tokens()
        .filter(|part| !part.kind().is_trivia())
        .collect();
    let [open, inner @ .., close] = children.as_slice() else {
        return None;
    };
    if open.kind() != SyntaxKind::L_PAREN || close.kind() != SyntaxKind::R_PAREN {
        return None;
    }
    for parts in inner.split(|part| part.kind() == SyntaxKind::COMMA) {
        if parts.is_empty() {
            continue;
        }
        let first = parts.first()?;
        let last = parts.last()?;
        if parts.len() == 1
            && (first.kind().is_literal()
                || matches!(first.kind(), SyntaxKind::TRUE_KW | SyntaxKind::FALSE_KW))
        {
            continue;
        }
        let (path, value, group) = match parts {
            [prefix @ .., eq, value] if eq.kind() == SyntaxKind::EQ => (prefix, Some(value), None),
            [prefix @ .., item] if item.kind() == SyntaxKind::TOKEN_TREE => (
                prefix,
                None,
                Some(TokenTree::cast(item.as_node()?.clone())?),
            ),
            path => (path, None, None),
        };
        let mut key = parent.to_owned();
        key.push('/');
        key.push_str(&path_key(path)?);
        if let Some(list) = group {
            members(&list, &key, result)?;
        } else {
            result.push(leaf(
                key,
                value,
                first.text_range().cover(last.text_range()),
            )?);
        }
    }
    Some(())
}

/// Enumerate a parsed decoration's path or recursively scoped members.
fn decoration_items(attr: &Attr) -> Option<Vec<SyntaxItem>> {
    let mut meta = attr.meta()?;
    if let Meta::UnsafeMeta(wrapper) = meta {
        meta = wrapper.meta()?;
    }
    let mut key = String::new();
    for token in meta
        .path()?
        .syntax()
        .descendants_with_tokens()
        .filter_map(NodeOrToken::into_token)
    {
        if !token.kind().is_trivia() {
            key.push_str(
                token
                    .text()
                    .strip_prefix(RAW_PREFIX)
                    .unwrap_or(token.text()),
            );
        }
    }
    let mut items = Vec::new();
    match meta {
        Meta::TokenTreeMeta(list) => members(&list.token_tree()?, &key, &mut items)?,
        Meta::PathMeta(_) => items.push(leaf(key, None, attr.syntax().text_range())?),
        Meta::KeyValueMeta(pair) => {
            let Expr::Literal(literal) = pair.expr()? else {
                return None;
            };
            items.push(leaf(
                key,
                Some(&literal.token().into()),
                attr.syntax().text_range(),
            )?);
        }
        Meta::CfgMeta(_) | Meta::CfgAttrMeta(_) | Meta::UnsafeMeta(_) => return None,
    }
    Some(items)
}
