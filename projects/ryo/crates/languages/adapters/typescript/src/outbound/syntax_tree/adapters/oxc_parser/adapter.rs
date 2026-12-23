//! Worker-owned allocation and lazy, file-scoped grammar access.
use super::binding_writer::ReferenceCounts;
use super::flow_writer::Cfg;
use super::grammar_writer::{ExpressionTraversal, Frame};
use super::pattern_writer::RegexFacts;
use super::types::{
    Entry, GrammarMapping, InvocationEdge, ScriptChildren, ScriptEffect, ScriptSlot, ScriptStorage,
};
use super::types::{ExpressionBuffer, ScriptChild};
use super::{binding_writer as bindings, constants, flow_writer as flow, grammar_writer, schemas};
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax, Kind, WrittenDigits};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::{Source, SyntaxTreeOutboundPort, Text};
use core::cell::{Cell, OnceCell, Ref, RefCell};
use core::ops::Index as _;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Comment;
use oxc_parser::{
    Parser, ParserReturn,
    config::{NoTokensParserConfig, TokensParserConfig},
};
use oxc_semantic::{Semantic, SemanticBuilder};
use oxc_span::GetSpan as _;
use oxc_syntax::number::{BigintBase, NumberBase};
use rustc_hash::FxHashMap;

use ryo_language::author::concepts::decoded::{interface::DecodedServicePort, types::FloatBits};

use ryo_language::walk::concepts::{
    syntax_stream::schema::{ExpressionKey, FileAnalysis, FileFlow, RawComment, SyntaxValue},
    syntax_tree::{
        interface::SyntaxTreeServicePort,
        schema::{NodeLookup, SyntaxToken, TokenLookup, TreeWork},
    },
    syntax_tree_provider::interface::{
        SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
    },
    syntax_visit::schema::SiblingSignificance,
    tree_consumer::interface::{TreeConsumerServicePort, TreeWalkServicePort as _},
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, Instruments, KindBits, NameText, PointName, SyntaxProperty,
    TokenDemand, connection::errors::WalkError,
};
/// File processing phases.
enum TreePoint {
    /// Validate input encoding.
    Encoding,
    /// Native parser only.
    Parse,
}
impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Encoding => concat!(module_path!(), stringify!(.encoding)).into(),
            TreePoint::Parse => concat!(module_path!(), stringify!(.parse)).into(),
        }
    }
}
/// The grammar and the worker's recorder.
pub(super) struct SyntaxTreeOxcParserAdapter<I, F, D> {
    /// Supplied by the caller.
    pub(super) kit: I,
    /// Language field vocabulary.
    pub(super) fields: F,
    /// Exact decimal decoding.
    pub(super) decoder: D,
}
impl<I: Instruments, F, D> SyntaxTreeOxcParserAdapter<I, F, D> {
    /// Bind the selected vocabulary.
    pub(super) fn new(kit: I, fields: F, decoder: D) -> Self {
        Self {
            kit,
            fields,
            decoder,
        }
    }
}
impl<I: Instruments, F: FieldHoldingServicePort, D: DecodedServicePort + Send + Sync + 'static>
    SyntaxTreeOutboundPort for SyntaxTreeOxcParserAdapter<I, F, D>
{
    type Provider<'a>
        = <Self as TreeBinding>::Reader<'a>
    where
        Self: 'a;
    fn text<'a>(&self, source: Source<'a>) -> Result<Text<'a>, WalkError> {
        admit(&self.kit, source)
    }
}
/// Validate UTF-8 before entering the native parser.
fn admit<'a>(kit: &impl Instruments, source: Source<'a>) -> Result<Text<'a>, WalkError> {
    kit.measure(TreePoint::Encoding.into(), || {
        str::from_utf8(source).map_err(|_error| WalkError::Rejected)
    })
}
/// Select the provider type at the adapter's composition boundary.
pub(super) trait TreeBinding {
    /// Reader borrowing the selected collaborator set.
    type Reader<'a>
    where
        Self: 'a;
}
/// Borrow the registered worker's native parser inputs.
pub(crate) struct LiveTreeReader<'a, I, F, D> {
    /// Recorder for admission and parsing.
    pub(super) kit: &'a I,
    /// Injected field vocabulary.
    pub(super) fields: &'a F,
    /// Exact number decoder.
    pub(super) decoder: &'a D,
}
/// Bind the parser loan to the grammar chosen in the adapter factory.
pub(super) trait NativeTreeSession {
    /// Reader borrowing this file's live parse.
    type Tree<'a, F: 'a, D: 'a>;
}
/// File-scoped loans.
pub(crate) struct ParseSessionService<'a, P: SyntaxTreeProviderServicePort, C>(
    &'a P,
    &'a mut C,
    &'a mut P::Storage,
);
impl<'a, P: SyntaxTreeProviderServicePort, C> From<(&'a P, &'a mut C, &'a mut P::Storage)>
    for ParseSessionService<'a, P, C>
{
    fn from((parser, consumer, storage): (&'a P, &'a mut C, &'a mut P::Storage)) -> Self {
        Self(parser, consumer, storage)
    }
}
/// File-local handle.
type Id = usize;
/// Signed scalar result.
type Magnitude = i64;
/// A navigation answer.
type Link = NodeLookup<Id>;
impl<I: Instruments, F: FieldHoldingServicePort, D: DecodedServicePort + Send + Sync + 'static>
    SyntaxTreeProviderServicePort for LiveTreeReader<'_, I, F, D>
{
    type Storage = ScriptStorage;
    fn storage(&self) -> Self::Storage {
        Self::Storage::default()
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ParseSessionService<'a, Self, C>
    where
        Self: 'a;
}
impl<
    I: Instruments,
    F: FieldHoldingServicePort,
    D: DecodedServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
> SyntaxTreeSessionServicePort for ParseSessionService<'_, LiveTreeReader<'_, I, F, D>, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: &[u8],
        tokens: TokenDemand,
    ) -> Result<(), WalkError> {
        let text = admit(self.0.kit, source)?;
        let dialect = schemas::dialect(file)?;
        let arena = &mut self.2.0;
        let result = {
            let parsed = self.0.kit.measure(TreePoint::Parse.into(), || {
                let parser = Parser::new(arena, text, dialect);
                match tokens {
                    TokenDemand::NodesOnly => parser.with_config(NoTokensParserConfig).parse(),
                    TokenDemand::WithTokens => parser.with_config(TokensParserConfig).parse(),
                }
            });
            if parsed.panicked {
                Err(WalkError::Rejected)
            } else {
                let tree = <Self as NativeTreeSession>::Tree::from((
                    file,
                    tokens,
                    &*arena,
                    &parsed,
                    self.0.fields,
                    self.0.decoder,
                ));
                C::Walk::from((&mut *self.1, &tree)).walk()
            }
        };
        arena.reset();
        if arena.capacity() > constants::ALLOCATOR_RETAIN_BYTES {
            *arena = Allocator::new();
        }
        result
    }
}
/// File-local loans and demand-driven analyses.
pub(super) struct SyntaxTreeReader<'a, F, D> {
    /// Dialect source.
    file: NameText<'a>,
    /// Token subscription for this file.
    demand: TokenDemand,
    /// Source and syntax.
    parsed: &'a ParserReturn<'a>,
    /// Regex storage.
    arena: &'a Allocator,
    /// Field vocabulary.
    fields: &'a F,
    /// Exact number decoder.
    decoder: &'a D,
    /// Stable node handles.
    nodes: RefCell<Vec<Entry<'a, Id>>>,
    /// Sparse invocation edges.
    ids: RefCell<FxHashMap<InvocationEdge, Id>>,
    /// Expanded productions.
    groups: RefCell<FxHashMap<Id, ScriptChildren<Id>>>,
    /// Ordered lexical stream.
    tokens: OnceCell<Vec<SyntaxToken>>,
    /// Source annotations.
    comments: OnceCell<Vec<RawComment>>,
    /// Reference information.
    semantic: OnceCell<Semantic<'a>>,
    /// Control graph.
    cfg: OnceCell<Result<Cfg<'a>, WalkError>>,
    /// Cached effects.
    effects: RefCell<FxHashMap<Id, ScriptEffect>>,
    /// One result per carrier span.
    patterns: RefCell<FxHashMap<ByteSpan, RegexFacts>>,
    /// Per-symbol reference counts.
    counts: RefCell<ReferenceCounts>,
    /// Measurement totals.
    work: Cell<TreeWork>,
    /// Parser issues.
    diagnostics: OnceCell<Vec<ByteSpan>>,
}
impl<'a, F, D>
    From<(
        NameText<'a>,
        TokenDemand,
        &'a Allocator,
        &'a ParserReturn<'a>,
        &'a F,
        &'a D,
    )> for SyntaxTreeReader<'a, F, D>
{
    fn from(
        (file, demand, arena, parsed, fields, decoder): (
            NameText<'a>,
            TokenDemand,
            &'a Allocator,
            &'a ParserReturn<'a>,
            &'a F,
            &'a D,
        ),
    ) -> Self {
        let root = Entry {
            native: AstKind::Program(&parsed.program),
            production: Node::Program,
            parent: Link::Missing,
            index: Count(0),
            field: Field::None.into(),
        };
        Self {
            file,
            demand,
            arena,
            parsed,
            fields,
            decoder,
            nodes: RefCell::new(vec![root]),
            ids: RefCell::default(),
            groups: RefCell::default(),
            tokens: OnceCell::new(),
            comments: OnceCell::new(),
            semantic: OnceCell::new(),
            cfg: OnceCell::new(),
            effects: RefCell::default(),
            patterns: RefCell::default(),
            counts: RefCell::default(),
            work: Cell::default(),
            diagnostics: OnceCell::new(),
        }
    }
}
impl<'a, F: FieldHoldingServicePort, D: DecodedServicePort> SyntaxTreeReader<'a, F, D> {
    /// Resolve a live handle.
    fn entry(&self, id: Id) -> Entry<'a, Id> {
        *self.nodes.borrow().index(id)
    }
    /// Allocate a stable handle for this edge.
    fn insert(
        &self,
        parent: Id,
        index: Count,
        production: Node,
        native: AstKind<'a>,
        field: FieldCode,
    ) -> Id {
        let mut nodes = self.nodes.borrow_mut();
        let id = nodes.len();
        nodes.push(Entry {
            native,
            production,
            parent: Link::Found(parent),
            index,
            field,
        });
        id
    }
    /// Only non-invocation nodes use a direct-child list.
    fn group(&self, id: Id) -> Ref<'_, ScriptChildren<Id>> {
        let Entry {
            native, production, ..
        } = self.entry(id);
        if !self.groups.borrow().contains_key(&id) {
            let group = {
                let mut frame = Frame::new(production, native);
                let mut group = ScriptChildren::default();
                for ScriptChild(child, kind) in grammar_writer::children(native) {
                    let positional = self.fields.positional(production, frame.position());
                    let field = frame.role(kind, child.span().start, positional).into();
                    let at = self.insert(id, Count(group.all.len()), kind, child, field);
                    group.all.push(at);
                    group.roles.entry(field).or_default().push(at);
                }
                group
            };
            assert!(
                self.groups.borrow_mut().insert(id, group).is_none(),
                stringify!(unique child group)
            );
        }
        Ref::map(self.groups.borrow(), |groups| groups.index(&id))
    }
    /// Iterative postorder, inspecting only children missing from this file's cache.
    fn effect(&self, id: Id) -> ScriptEffect {
        let mut effects = self.effects.borrow_mut();
        if let Some(&effect) = effects.get(&id) {
            return effect;
        }
        let mut pending = vec![(id, 0)];
        while let Some(&mut (node, ref mut index)) = pending.last_mut() {
            let native = self.entry(node).native;
            let effect = if *index == 0
                && matches!(
                    native,
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                ) {
                ScriptEffect::Pure
            } else if *index == 0 && schemas::effect(native) == ScriptEffect::Observable {
                ScriptEffect::Observable
            } else if let Link::Found(child) = self.child(node, Count(*index)) {
                match effects.get(&child) {
                    Some(ScriptEffect::Observable) => ScriptEffect::Observable,
                    Some(ScriptEffect::Pure) => {
                        *index += 1;
                        continue;
                    }
                    None => {
                        pending.push((child, 0));
                        continue;
                    }
                }
            } else {
                ScriptEffect::Pure
            };
            assert!(
                effects.insert(node, effect).is_none(),
                stringify!(unique syntax entry)
            );
            pending.truncate(pending.len() - 1);
        }
        *effects.index(&id)
    }
    /// Merge parser tokens and comments once. A template quasi may be strictly
    /// inside one token, so clamp both end positions independently.
    fn lexical(&self, node: Id) -> &[SyntaxToken] {
        assert_eq!(
            self.demand,
            TokenDemand::WithTokens,
            stringify!(lexical demand required)
        );
        let span = self.entry(node).native.span();
        let table = self.tokens.get_or_init(|| {
            let tokens = &self.parsed.tokens;
            let comments = &self.parsed.program.comments;
            let mut result = Vec::with_capacity(tokens.len() + comments.len());
            let mut pending = comments.iter().peekable();
            let comment = |annotation: &Comment| SyntaxToken {
                span: bindings::bytes(annotation.span),
                kind: syntax::kind_bits(Kind::Token(if annotation.is_line() {
                    Token::Line
                } else {
                    Token::Block
                })),
                significance: SiblingSignificance::Trivia,
            };
            for token in tokens {
                while let Some(annotation) =
                    pending.next_if(|annotation| annotation.span.start < token.start())
                {
                    result.push(comment(annotation));
                }
                if token.start() < token.end() {
                    result.push(SyntaxToken {
                        span: bindings::bytes(token.span()),
                        kind: syntax::kind_bits(Kind::Token(schemas::token_kind(token.kind()))),
                        significance: SiblingSignificance::Significant,
                    });
                }
            }
            result.extend(pending.map(comment));
            let mut work = self.work.get();
            work.tokens_scanned += u64::try_from(result.len()).unwrap_or(u64::MAX);
            self.work.set(work);
            result
        });
        let first = table.partition_point(|token| token.span.start.0 < span.start);
        let end = table
            .partition_point(|token| token.span.end.0 <= span.end)
            .max(first);
        table.split_at(end).0.split_at(first).1
    }
    /// Prefer an existing graph's symbol table.
    fn semantic(&self) -> &Semantic<'a> {
        if let Some(Ok(cfg)) = self.cfg.get() {
            return &cfg.semantic;
        }
        self.semantic.get_or_init(|| {
            let mut work = self.work.get();
            work.analysis = FileAnalysis::Semantic;
            self.work.set(work);
            SemanticBuilder::new()
                .with_build_nodes(work.analysis == FileAnalysis::Semantic)
                .build(&self.parsed.program)
                .semantic
        })
    }
    /// Demand control flow independently of name resolution.
    fn graph(&self) -> Result<&Cfg<'a>, WalkError> {
        self.cfg
            .get_or_init(|| {
                let mut work = self.work.get();
                work.analysis = FileAnalysis::ControlFlow;
                self.work.set(work);
                flow::build(
                    SemanticBuilder::new_linter()
                        .build(&self.parsed.program)
                        .semantic,
                )
            })
            .as_ref()
            .map_err(|error| *error)
    }
    /// Read scalar facts without semantic analysis.
    fn scalar(&self, native: AstKind<'a>, property: SyntaxProperty) -> SyntaxValue {
        let raw = native.span().source_text(self.parsed.program.source_text);
        let number = |value: Magnitude| SyntaxValue::Number(value.into());
        match (native, property) {
            (AstKind::NumericLiteral(it), SyntaxProperty::NumericExact) => {
                let digits = WrittenDigits::from(NameText::from(raw));
                let Some(written) = (&digits).into() else {
                    return number(0);
                };
                number(i64::from(
                    self.decoder
                        .exact_digits(written, FloatBits::from(it.value.to_bits()))
                        == Flag::Raised,
                ))
            }
            (AstKind::NumericLiteral(it), SyntaxProperty::NumericRadix) => number(match it.base {
                NumberBase::Binary => 2,
                NumberBase::Octal => 8,
                NumberBase::Hex => 16,
                NumberBase::Decimal | NumberBase::Float => 10,
            }),
            (AstKind::BigIntLiteral(it), SyntaxProperty::NumericRadix) => number(match it.base {
                BigintBase::Binary => 2,
                BigintBase::Octal => 8,
                BigintBase::Hex => 16,
                BigintBase::Decimal => 10,
            }),
            (AstKind::NumericLiteral(it), SyntaxProperty::NumericValue) => it
                .value
                .to_string()
                .parse()
                .map_or(SyntaxValue::Absent, number),
            (AstKind::BigIntLiteral(it), SyntaxProperty::NumericValue) => {
                it.value.parse().map_or(SyntaxValue::Absent, number)
            }
            (AstKind::NumericLiteral(_), SyntaxProperty::NumericWidth) => number(64),
            (AstKind::NumericLiteral(it), SyntaxProperty::NumericFloat) => {
                number(i64::from(it.base == NumberBase::Float))
            }
            (
                AstKind::NumericLiteral(_) | AstKind::BigIntLiteral(_),
                SyntaxProperty::NumericDigits,
            ) => SyntaxValue::Text(raw.trim_end_matches('n').to_owned()),
            (AstKind::NumericLiteral(it), SyntaxProperty::StaticName) => {
                SyntaxValue::Text(it.value.to_string())
            }
            (AstKind::BigIntLiteral(it), SyntaxProperty::StaticName) => {
                SyntaxValue::Text(it.value.to_string())
            }
            (
                AstKind::BooleanLiteral(_) | AstKind::RegExpLiteral(_) | AstKind::NullLiteral(_),
                SyntaxProperty::StaticName,
            ) => SyntaxValue::Text(raw.to_owned()),
            (_, SyntaxProperty::StaticName) if let Some(name) = native.identifier_name() => {
                SyntaxValue::Text(name.to_string())
            }
            (_, SyntaxProperty::StaticName | SyntaxProperty::StringDecoded) => {
                bindings::decoded(native).map_or(SyntaxValue::Absent, |value| {
                    SyntaxValue::Text(value.to_owned())
                })
            }
            (_, SyntaxProperty::StringEscaped) if bindings::decoded(native).is_ok() => {
                number(i64::from(raw.contains('\\')))
            }
            (_, _) => SyntaxValue::Absent,
        }
    }
    /// Cache successful and malformed regex parses.
    fn pattern(
        &self,
        kind: AstKind<'a>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let span = kind.span();
        let source = self.parsed.program.source_text;
        let mut patterns = self.patterns.borrow_mut();
        let key = bindings::bytes(span);
        if let Some(pattern) = patterns.get(&key) {
            return pattern.value(property);
        }
        let input = if let AstKind::RegExpLiteral(_) = kind {
            bindings::literal(source, span)
        } else if matches!(kind, AstKind::CallExpression(_) | AstKind::NewExpression(_)) {
            bindings::carrier(self.semantic(), kind)
        } else {
            return Ok(SyntaxValue::Absent);
        };
        let Ok(input) = input else {
            return Ok(SyntaxValue::Absent);
        };
        let parsed = RegexFacts::parse(self.arena, source, span, &input);
        patterns.entry(key).or_insert(parsed).value(property)
    }
}
impl<F: FieldHoldingServicePort, D: DecodedServicePort> SyntaxTreeServicePort
    for SyntaxTreeReader<'_, F, D>
{
    type Node = Id;
    fn root(&self) -> Id {
        0
    }
    fn file(&self) -> NameText<'_> {
        self.file
    }
    fn source(&self) -> &[u8] {
        self.parsed.program.source_text.as_bytes()
    }
    fn analysis_state(&self) -> TreeWork {
        self.work.get()
    }
    fn span(&self, node: Id) -> ByteSpan {
        bindings::bytes(self.entry(node).native.span())
    }
    fn kind(&self, node: Id) -> KindBits {
        syntax::kind_bits(Kind::Node(self.entry(node).production))
    }
    fn tag(&self, node: Id) -> KindBits {
        schemas::tag(self.entry(node).native).into()
    }
    fn field(&self, node: Id) -> FieldCode {
        self.entry(node).field
    }
    fn ordinal(&self, node: Id) -> Count {
        self.entry(node).index
    }
    fn significant(&self, node: Id) -> Count {
        self.ordinal(node)
    }
    fn significance(&self, node: Id) -> SiblingSignificance {
        assert!(
            node < self.nodes.borrow().len(),
            stringify!(live production)
        );
        SiblingSignificance::Significant
    }
    fn parent(&self, node: Id) -> Link {
        self.entry(node).parent
    }
    fn first_child(&self, node: Id) -> Link {
        self.child(node, Count(0))
    }
    fn next_sibling(&self, node: Id) -> Link {
        let entry = self.entry(node);
        let Link::Found(parent) = entry.parent else {
            return Link::Missing;
        };
        self.child(parent, Count(entry.index.0 + 1))
    }
    fn prev_sibling(&self, node: Id) -> Link {
        let entry = self.entry(node);
        let Link::Found(parent) = entry.parent else {
            return Link::Missing;
        };
        entry
            .index
            .0
            .checked_sub(1)
            .map_or(Link::Missing, |i| self.child(parent, Count(i)))
    }
    fn child_count(&self, node: Id) -> Count {
        match grammar_writer::invocation(self.entry(node).native) {
            NodeLookup::Found(call) => Count(call.range(Field::Arguments.into()).end),
            NodeLookup::Missing => Count(self.group(node).all.len()),
        }
    }
    fn child(&self, node: Id, index: Count) -> Link {
        match grammar_writer::invocation(self.entry(node).native) {
            NodeLookup::Found(call) => {
                let NodeLookup::Found(ScriptSlot { native, field }) = call.slot(index.0) else {
                    return Link::Missing;
                };
                let GrammarMapping::Emit(kind) = schemas::node_kind(native) else {
                    return Link::Missing;
                };
                Link::Found(
                    *self
                        .ids
                        .borrow_mut()
                        .entry(InvocationEdge {
                            parent: Count(node),
                            index,
                        })
                        .or_insert_with(|| self.insert(node, index, kind, native, field)),
                )
            }
            NodeLookup::Missing => self
                .group(node)
                .all
                .get(index.0)
                .copied()
                .map_or(Link::Missing, Link::Found),
        }
    }
    fn field_child_count(&self, node: Id, field: FieldCode) -> Count {
        match grammar_writer::invocation(self.entry(node).native) {
            NodeLookup::Found(call) => Count(call.range(field).len()),
            NodeLookup::Missing => Count(self.group(node).roles.get(&field).map_or(0, Vec::len)),
        }
    }
    fn field_child(&self, node: Id, field: FieldCode, index: Count) -> Link {
        match grammar_writer::invocation(self.entry(node).native) {
            NodeLookup::Found(call) => call
                .range(field)
                .nth(index.0)
                .map_or(Link::Missing, |slot| self.child(node, Count(slot))),
            NodeLookup::Missing => self
                .group(node)
                .roles
                .get(&field)
                .and_then(|nodes| nodes.get(index.0))
                .copied()
                .map_or(Link::Missing, Link::Found),
        }
    }
    fn token_count(&self, node: Id) -> Count {
        Count(self.lexical(node).len())
    }
    fn token(&self, node: Id, index: Count) -> TokenLookup {
        self.lexical(node)
            .get(index.0)
            .copied()
            .map_or(TokenLookup::Missing, TokenLookup::Found)
    }
    fn comments(&self) -> &[RawComment] {
        let program = &self.parsed.program;
        self.comments.get_or_init(|| {
            program
                .comments
                .iter()
                .map(|comment| bindings::raw_comment(comment, program.source_text))
                .collect()
        })
    }
    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Ok(&self.graph()?.graph)
    }
    fn diagnostics(&self) -> &[ByteSpan] {
        self.diagnostics.get_or_init(|| {
            self.parsed
                .diagnostics
                .iter()
                .filter_map(|issue| issue.labels.as_slice().first())
                .map(|label| ByteSpan {
                    start: label.offset().into(),
                    end: label.offset().saturating_add(label.len()).into(),
                })
                .collect()
        })
    }
    fn fact(&self, node: Id, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let mut work = self.work.get();
        work.facts_queried += 1;
        self.work.set(work);
        let native = self.entry(node).native;
        let source = self.parsed.program.source_text;

        let number = |value: Magnitude| SyntaxValue::Number(value.into());
        Ok(match property {
            SyntaxProperty::ExpressionPure => {
                number(i64::from(self.effect(node) == ScriptEffect::Pure))
            }
            SyntaxProperty::ExpressionKey => {
                let mut shape = ExpressionBuffer::default();
                grammar_writer::descend(
                    &mut <Self as ExpressionTraversal>::Writer::from((&mut shape, source)),
                    native,
                );
                SyntaxValue::Expression(ExpressionKey {
                    shape: shape.0.into(),
                    literals: Box::new([]),
                })
            }
            SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternStatus => self.pattern(native, property)?,
            SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
            | SyntaxProperty::FlowReachable => {
                let cfg = self.graph()?;
                flow::answer(
                    &cfg.semantic,
                    cfg.semantic.nodes().get_node(native.node_id()),
                    property,
                    &cfg.live,
                )
                .unwrap_or(SyntaxValue::Absent)
            }
            SyntaxProperty::BindingId
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::ScopeId => {
                let semantic = self.semantic();
                bindings::answer(
                    semantic,
                    semantic.nodes().get_node(native.node_id()),
                    property,
                    &mut self.counts.borrow_mut(),
                )
                .unwrap_or(SyntaxValue::Absent)
            }
            SyntaxProperty::StringDecoded | SyntaxProperty::StringEscaped
                if matches!(native, AstKind::IdentifierReference(_)) =>
            {
                let semantic = self.semantic();
                bindings::answer(
                    semantic,
                    semantic.nodes().get_node(native.node_id()),
                    property,
                    &mut self.counts.borrow_mut(),
                )
                .unwrap_or(SyntaxValue::Absent)
            }
            SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericExact
            | SyntaxProperty::NumericWidth
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericDigits => self.scalar(native, property),
            SyntaxProperty::NumericSuffix
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::NumericFractionLength
            | SyntaxProperty::NumericIntegerLength
            | SyntaxProperty::NumericFractionGroup
            | SyntaxProperty::NumericIntegerGroup
            | SyntaxProperty::StringRaw
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem => return Err(WalkError::Unsupported),
        })
    }
}
