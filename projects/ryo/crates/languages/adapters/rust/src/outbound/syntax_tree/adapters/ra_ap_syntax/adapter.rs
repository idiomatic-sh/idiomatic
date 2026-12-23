//! Direct Rowan links. Only an indexed child query builds a sibling group.
use super::types::{Incoming, RowanChildren, RowanEffect, RowanStorage};
use super::{decoration_writer, schemas};
use crate::domain::fields::{interface::FieldsServicePort, types::SiblingContext};
use crate::domain::labels::types::{Closing, Field, Following, Precedence};
use crate::domain::syntax::types as syntax;
use crate::outbound::syntax_tree::interface::{Source, SyntaxTreeOutboundPort, Text};
use core::cell::Ref;
use core::cell::{Cell, OnceCell, RefCell};
use core::ops::Index as _;
use ra_ap_syntax::ast::{Attr, Expr};
use ra_ap_syntax::{
    AstNode as _, Edition, NodeOrToken, SourceFile, SyntaxKind, SyntaxNode, TextRange, TextSize,
};
use rustc_hash::FxHashMap;
use ryo_language::TokenDemand;
use ryo_language::walk::concepts::{
    syntax_stream::schema::{FileFlow, RawComment, SyntaxValue},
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
    ByteSpan, Count, FieldCode, Instruments, KindBits, NameText, Offset, PointName, SyntaxProperty,
    connection::errors::WalkError,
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
pub(super) struct SyntaxTreeRaApSyntaxAdapter<I, F> {
    /// Supplied by the caller.
    pub(super) kit: I,
    /// Language field vocabulary.
    pub(super) fields: F,
}
impl<I: Instruments, F> SyntaxTreeRaApSyntaxAdapter<I, F> {
    /// Bind the selected vocabulary.
    pub(super) fn new(kit: I, fields: F) -> Self {
        Self { kit, fields }
    }
}
impl<I: Instruments, F: FieldsServicePort + Send + Sync + 'static> SyntaxTreeOutboundPort
    for SyntaxTreeRaApSyntaxAdapter<I, F>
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
pub(crate) struct LiveTreeReader<'a, I, F> {
    /// Recorder for admission and parsing.
    pub(super) kit: &'a I,
    /// Injected field vocabulary.
    pub(super) fields: &'a F,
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
/// A navigation answer.
type Link = NodeLookup<Id>;
impl<I: Instruments, F: FieldsServicePort + Send + Sync + 'static> SyntaxTreeProviderServicePort
    for LiveTreeReader<'_, I, F>
{
    type Storage = RowanStorage;
    fn storage(&self) -> Self::Storage {
        Self::Storage::default()
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ParseSessionService<'a, Self, C>
    where
        Self: 'a;
}
impl<I: Instruments, F: FieldsServicePort + Send + Sync + 'static, C: TreeConsumerServicePort>
    SyntaxTreeSessionServicePort for ParseSessionService<'_, LiveTreeReader<'_, I, F>, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: &[u8],
        tokens: TokenDemand,
    ) -> Result<(), WalkError> {
        let text = admit(self.0.kit, source)?;
        let parsed = self.0.kit.measure(TreePoint::Parse.into(), || {
            SourceFile::parse(text, Edition::CURRENT)
        });
        let root = parsed.syntax_node();
        let diagnostics = || {
            parsed
                .errors()
                .iter()
                .map(|error| bytes(error.range()))
                .collect()
        };
        let mut storage = RefCell::new(core::mem::take(&mut self.2.0));
        storage.get_mut().push(root.clone());
        let tree = <Self as NativeTreeSession>::Tree::from((
            file,
            source,
            tokens,
            self.0.fields,
            &storage,
            root,
            diagnostics,
        ));
        let result = C::Walk::from((&mut *self.1, &tree)).walk();
        self.2.0 = storage.into_inner();
        self.2.0.clear();
        result
    }
}
/// Boundary between two grammar roles.
enum GrammarSeparator {
    /// No separating keyword or punctuation.
    Unseen,
    /// First separating token.
    At(TextSize),
}
/// Handles refer to native nodes. No edges are stored during traversal.
pub(super) struct SyntaxTreeReader<'a, F, D> {
    /// Original path.
    file: NameText<'a>,
    /// UTF-8 bytes.
    source: Source<'a>,
    /// Role resolver.
    fields: &'a F,
    /// Live handles.
    nodes: &'a RefCell<Vec<SyntaxNode>>,
    /// Lexical coverage requested for this parse.
    demand: TokenDemand,
    /// Canonical identity.
    ids: RefCell<FxHashMap<SyntaxNode, Id>>,
    /// Requested groups.
    groups: RefCell<FxHashMap<Id, RowanChildren<Id>>>,
    /// Memoized native subtree effects.
    effects: RefCell<FxHashMap<Id, RowanEffect>>,
    /// Sorted lexical index.
    tokens: OnceCell<Vec<SyntaxToken>>,
    /// Raw source annotations.
    comments: OnceCell<Vec<RawComment>>,
    /// Validation is deferred until diagnostics are requested.
    validate: D,
    /// Parser and validation errors in file coordinates.
    diagnostics: OnceCell<Vec<ByteSpan>>,
    /// Demand counters.
    work: Cell<TreeWork>,
}
impl<'a, F, D>
    From<(
        NameText<'a>,
        Source<'a>,
        TokenDemand,
        &'a F,
        &'a RefCell<Vec<SyntaxNode>>,
        SyntaxNode,
        D,
    )> for SyntaxTreeReader<'a, F, D>
{
    fn from(
        (file, source, demand, fields, nodes, root, validate): (
            NameText<'a>,
            Source<'a>,
            TokenDemand,
            &'a F,
            &'a RefCell<Vec<SyntaxNode>>,
            SyntaxNode,
            D,
        ),
    ) -> Self {
        Self {
            file,
            source,
            demand,
            fields,
            nodes,
            validate,
            ids: RefCell::new([(root, 0)].into_iter().collect()),
            groups: RefCell::default(),
            effects: RefCell::default(),
            tokens: OnceCell::new(),
            comments: OnceCell::new(),
            work: Cell::default(),
            diagnostics: OnceCell::new(),
        }
    }
}
/// Retain parser coordinates.
fn bytes(range: TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset(range.start().into()),
        end: Offset(range.end().into()),
    }
}
impl<F: FieldsServicePort, D: Fn() -> Vec<ByteSpan>> SyntaxTreeReader<'_, F, D> {
    /// Recover the native cursor.
    fn native(&self, id: Id) -> SyntaxNode {
        self.nodes.borrow().index(id).clone()
    }
    /// Assign an identity without inspecting siblings.
    fn id(&self, node: SyntaxNode) -> Id {
        *self
            .ids
            .borrow_mut()
            .entry(node.clone())
            .or_insert_with(|| {
                let mut nodes = self.nodes.borrow_mut();
                let id = nodes.len();
                nodes.push(node);
                id
            })
    }
    /// Materialize the requested parent's positional facts once.
    fn group(&self, id: Id) -> Ref<'_, RowanChildren<Id>> {
        if !self.groups.borrow().contains_key(&id) {
            let parent = self.native(id);
            let boundary = parent
                .children_with_tokens()
                .find(|item| {
                    matches!(
                        (parent.kind(), item.kind()),
                        (SyntaxKind::IF_EXPR, SyntaxKind::ELSE_KW)
                            | (SyntaxKind::IMPL, SyntaxKind::FOR_KW)
                            | (
                                SyntaxKind::RANGE_EXPR | SyntaxKind::RANGE_PAT,
                                SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                            )
                    )
                })
                .map_or(GrammarSeparator::Unseen, |item| {
                    GrammarSeparator::At(item.text_range().start())
                });
            let mut prior = Precedence::Alone;
            let mut trees = Precedence::Alone;
            let mut group = RowanChildren::default();
            let mut significant = 0;
            for node in parent.children() {
                let closing = if node.next_sibling().is_none() {
                    Closing::Last
                } else {
                    Closing::NotLast
                };
                let separator = match boundary {
                    GrammarSeparator::Unseen => Following::Unseparated,
                    GrammarSeparator::At(at) if node.text_range().start() < at => Following::Before,
                    GrammarSeparator::At(_) => Following::After,
                };
                let role = self.fields.role(
                    schemas::kind_of(parent.kind()),
                    schemas::kind_of(node.kind()),
                    SiblingContext {
                        prior,
                        trees,
                        closing,
                        separator,
                    },
                );
                let child = self.id(node.clone());
                assert!(
                    group
                        .incoming
                        .insert(
                            child,
                            Incoming {
                                field: role,
                                index: Count(group.all.len()),
                                significant: Count(significant)
                            }
                        )
                        .is_none(),
                    stringify!(unique syntax entry)
                );
                group.all.push(child);
                group.roles.entry(role).or_default().push(child);
                if node.kind() != SyntaxKind::ATTR {
                    prior = Precedence::Preceded;
                    significant += 1;
                }
                if node.kind() == SyntaxKind::TOKEN_TREE {
                    trees = Precedence::Preceded;
                }
            }
            assert!(
                self.groups.borrow_mut().insert(id, group).is_none(),
                stringify!(unique syntax entry)
            );
        }
        Ref::map(self.groups.borrow(), |groups| groups.index(&id))
    }
    /// Root has no incoming edge.
    fn incoming(&self, node: Id) -> Incoming {
        let Link::Found(parent) = self.parent(node) else {
            return Incoming {
                field: FieldCode(0),
                index: Count(0),
                significant: Count(0),
            };
        };
        *self.group(parent).incoming.index(&node)
    }
    /// Fold direct children bottom up, pruning previously classified subtrees.
    fn effect(&self, id: Id) -> RowanEffect {
        let mut cache = self.effects.borrow_mut();
        if let Some(&effect) = cache.get(&id) {
            return effect;
        }
        let mut pending = vec![(id, self.native(id).children())];
        while let Some((current, children)) = pending.last_mut() {
            if let Some(child) = children.next() {
                let next = self.id(child.clone());
                match cache.get(&next) {
                    Some(RowanEffect::Observable) => {
                        assert!(
                            cache.insert(*current, RowanEffect::Observable).is_none(),
                            stringify!(unique syntax entry)
                        );
                    }
                    Some(RowanEffect::Pure) => {}
                    None => pending.push((next, child.children())),
                }
            } else {
                let result = schemas::local_effect(self.native(*current));
                assert!(
                    cache.insert(*current, result).is_none(),
                    stringify!(unique syntax entry)
                );
            }
            while let Some((done, _)) = pending.last() {
                let Some(&effect) = cache.get(done) else {
                    break;
                };
                pending.truncate(pending.len() - 1);
                if effect == RowanEffect::Observable
                    && let Some((parent, _)) = pending.last()
                {
                    assert!(
                        cache.insert(*parent, effect).is_none(),
                        stringify!(unique syntax entry)
                    );
                }
            }
        }
        *cache.index(&id)
    }
    /// Index tokens once for every nested slice.
    fn lexical(&self, node: Id) -> &[SyntaxToken] {
        let span = self.span(node);
        let tokens = self.tokens.get_or_init(|| {
            let tokens: Vec<_> = self
                .native(0)
                .descendants_with_tokens()
                .filter_map(NodeOrToken::into_token)
                .map(|token| SyntaxToken {
                    span: bytes(token.text_range()),
                    kind: syntax::kind_bits(schemas::kind_of(token.kind())),
                    significance: if token.kind().is_trivia() {
                        SiblingSignificance::Trivia
                    } else {
                        SiblingSignificance::Significant
                    },
                })
                .collect();
            let mut work = self.work.get();
            work.tokens_scanned += u64::try_from(tokens.len()).unwrap_or(u64::MAX);
            self.work.set(work);
            tokens
        });
        let first = tokens.partition_point(|token| token.span.start.0 < span.start.0);
        let end = tokens
            .partition_point(|token| token.span.end.0 <= span.end.0)
            .max(first);
        tokens.split_at(end).0.split_at(first).1
    }
}
impl<F: FieldsServicePort, D: Fn() -> Vec<ByteSpan>> SyntaxTreeServicePort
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
        self.source
    }
    fn analysis_state(&self) -> TreeWork {
        self.work.get()
    }
    fn span(&self, node: Id) -> ByteSpan {
        bytes(self.native(node).text_range())
    }
    fn kind(&self, node: Id) -> KindBits {
        syntax::kind_bits(schemas::kind_of(self.native(node).kind()))
    }
    fn tag(&self, node: Id) -> KindBits {
        let parent = self.native(node);
        parent
            .children_with_tokens()
            .filter_map(NodeOrToken::into_token)
            .map(|token| schemas::kind_of(token.kind()))
            .find(|&token| {
                self.fields
                    .token_role(schemas::kind_of(parent.kind()), token)
                    == Field::Op
            })
            .map_or(KindBits(0), syntax::kind_bits)
    }
    fn field(&self, node: Id) -> FieldCode {
        self.incoming(node).field
    }
    fn ordinal(&self, node: Id) -> Count {
        self.incoming(node).index
    }
    fn significant(&self, node: Id) -> Count {
        self.incoming(node).significant
    }
    fn significance(&self, node: Id) -> SiblingSignificance {
        if self.native(node).kind() == SyntaxKind::ATTR {
            SiblingSignificance::Trivia
        } else {
            SiblingSignificance::Significant
        }
    }
    fn first_child(&self, node: Id) -> Link {
        self.native(node)
            .first_child()
            .map_or(Link::Missing, |child| Link::Found(self.id(child)))
    }
    fn next_sibling(&self, node: Id) -> Link {
        self.native(node)
            .next_sibling()
            .map_or(Link::Missing, |child| Link::Found(self.id(child)))
    }
    fn prev_sibling(&self, node: Id) -> Link {
        self.native(node)
            .prev_sibling()
            .map_or(Link::Missing, |child| Link::Found(self.id(child)))
    }
    fn parent(&self, node: Id) -> Link {
        self.native(node)
            .parent()
            .map_or(Link::Missing, |child| Link::Found(self.id(child)))
    }
    fn child_count(&self, node: Id) -> Count {
        Count(self.group(node).all.len())
    }
    fn child(&self, node: Id, index: Count) -> Link {
        self.group(node)
            .all
            .get(index.0)
            .copied()
            .map_or(Link::Missing, Link::Found)
    }
    fn field_child_count(&self, node: Id, field: FieldCode) -> Count {
        Count(self.group(node).roles.get(&field).map_or(0, Vec::len))
    }
    fn field_child(&self, node: Id, field: FieldCode, index: Count) -> Link {
        self.group(node)
            .roles
            .get(&field)
            .and_then(|list| list.get(index.0))
            .copied()
            .map_or(Link::Missing, Link::Found)
    }
    fn token_count(&self, node: Id) -> Count {
        assert_eq!(
            self.demand,
            TokenDemand::WithTokens,
            stringify!(lexical demand required)
        );
        Count(self.lexical(node).len())
    }
    fn token(&self, node: Id, index: Count) -> TokenLookup {
        assert_eq!(
            self.demand,
            TokenDemand::WithTokens,
            stringify!(lexical demand required)
        );
        self.lexical(node)
            .get(index.0)
            .copied()
            .map_or(TokenLookup::Missing, TokenLookup::Found)
    }
    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.lexical(0)
                .iter()
                .filter(|token| {
                    token.kind == syntax::kind_bits(schemas::kind_of(SyntaxKind::COMMENT))
                })
                .map(|token| {
                    let span = token.span;
                    let start = usize::from(TextSize::from(span.start.0));

                    RawComment {
                        span,
                        body: ByteSpan {
                            start: Offset(span.start.0 + 2),
                            end: Offset(
                                if self.source.get(start + 1) == Some(&b'*')
                                    && self
                                        .source
                                        .get(start..usize::from(TextSize::from(span.end.0)))
                                        .is_some_and(|raw| raw.ends_with(schemas::BLOCK_CLOSE))
                                {
                                    span.end.0 - 2
                                } else {
                                    span.end.0
                                },
                            ),
                        },
                    }
                })
                .collect()
        })
    }
    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn diagnostics(&self) -> &[ByteSpan] {
        self.diagnostics.get_or_init(&self.validate)
    }
    fn fact(&self, node: Id, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let mut work = self.work.get();
        work.facts_queried += 1;
        self.work.set(work);
        let native = self.native(node);
        match property {
            SyntaxProperty::DecorationItem
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationTarget => {
                let Some(attr) = Attr::cast(native) else {
                    return Ok(SyntaxValue::Absent);
                };
                let base = self.span(node).start.0;
                Ok(if property == SyntaxProperty::DecorationItem {
                    decoration_writer::decoration_items(&attr).map_or(
                        SyntaxValue::Absent,
                        |mut items| {
                            for item in &mut items {
                                item.span.start.0 -= base;
                                item.span.end.0 -= base;
                            }
                            SyntaxValue::Items(items.into_boxed_slice())
                        },
                    )
                } else if property == SyntaxProperty::DecorationArguments {
                    attr.as_simple_call()
                        .map_or(SyntaxValue::Absent, |(_, args)| {
                            SyntaxValue::Text(args.to_string())
                        })
                } else {
                    attr.path().map_or(SyntaxValue::Absent, |path| {
                        SyntaxValue::Text(path.to_string())
                    })
                })
            }
            SyntaxProperty::ExpressionKey => Ok(schemas::expression_key(&native)),
            SyntaxProperty::ExpressionPure => Ok(if Expr::can_cast(native.kind()) {
                SyntaxValue::Number(i64::from(self.effect(node) == RowanEffect::Pure).into())
            } else {
                SyntaxValue::Absent
            }),
            SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericWidth
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::NumericFractionLength
            | SyntaxProperty::NumericIntegerLength
            | SyntaxProperty::NumericFractionGroup
            | SyntaxProperty::NumericIntegerGroup
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped => {
                let span = self.span(node);
                let text = str::from_utf8(
                    self.source
                        .get(
                            usize::from(TextSize::from(span.start.0))
                                ..usize::from(TextSize::from(span.end.0)),
                        )
                        .ok_or(WalkError::Library)?,
                )
                .map_err(|_error| WalkError::Library)?;
                Ok(Expr::cast(native).map_or(SyntaxValue::Absent, |expr| {
                    schemas::expression_property(expr, text, property)
                        .unwrap_or(SyntaxValue::Absent)
                }))
            }
            SyntaxProperty::StaticName
            | SyntaxProperty::NumericExact
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::ScopeId
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::BindingTarget => Err(WalkError::Unsupported),
        }
    }
}
