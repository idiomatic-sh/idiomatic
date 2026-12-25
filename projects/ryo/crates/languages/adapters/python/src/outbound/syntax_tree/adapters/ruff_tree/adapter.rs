//! Zero-copy `SyntaxTreeServicePort` implementation over `ruff_python_parser::Parsed<Mod>`.

use super::passes::bindings::PyBindings;
use super::schemas;
use super::types::{ParentNode, PyNode, RuffTreeStorage, StringContext};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::settings::Settings;
use core::cell::OnceCell;
use ruff_python_ast::{AnyNodeRef, Mod};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FlowDemand, KindMask, NodeFacts, NodeOperator, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName,
    SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::collections::HashMap;

/// Exclusive measurement points owned by `ruff_tree`.
enum TreePoint {
    /// Allocate worker-local scratch.
    Storage,
    /// Parse module via `ruff_python_parser::parse_unchecked`.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily evaluate a single node-local language fact.
    Fact,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => concat!(module_path!(), ".storage").into(),
            TreePoint::Parse => concat!(module_path!(), ".parse").into(),
            TreePoint::Comments => concat!(module_path!(), ".comments").into(),
            TreePoint::Fact => concat!(module_path!(), ".fact").into(),
        }
    }
}

/// Zero-shadow-tree Python syntax-tree adapter.
#[derive(Debug)]
pub(super) struct RuffTreeAdapter<I, F, G> {
    /// Target Python version and parser settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// ASDL child-field classifier injected by the provider.
    fields: F,
    /// Field-code encoder injected by the provider.
    nodes: G,
}

impl<I: Instruments, F, G> RuffTreeAdapter<I, F, G> {
    /// Bind the adapter to Python settings, instruments, and field services.
    pub(super) const fn new(settings: Settings, instruments: I, fields: F, nodes: G) -> Self {
        Self {
            settings,
            instruments,
            fields,
            nodes,
        }
    }

    /// Allocate worker-local scratch with measured accounting.
    pub(super) fn allocate_storage(&self) -> RuffTreeStorage {
        self.instruments
            .measure(TreePoint::Storage.into(), RuffTreeStorage::default)
    }
}

/// Bound per-worker session lending one borrowed `RuffSyntaxTree` per Python file.
pub(super) struct RuffTreeSession<'a, I, F, G, C> {
    /// Owning adapter with settings, instruments, and field services.
    adapter: &'a RuffTreeAdapter<I, F, G>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable scratch.
    _storage: &'a mut RuffTreeStorage,
}

impl<'a, I, F, G, C>
    From<(
        &'a RuffTreeAdapter<I, F, G>,
        &'a mut C,
        &'a mut RuffTreeStorage,
    )> for RuffTreeSession<'a, I, F, G, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a RuffTreeAdapter<I, F, G>,
            &'a mut C,
            &'a mut RuffTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            _storage: storage,
        }
    }
}

/// Read-only pure language-fact view over one borrowed `ruff_python_parser::Parsed<Mod>`.
pub(super) struct RuffSyntaxTree<'ast, I, F, G> {
    /// Borrowed parsed module and pre-lexed token slice.
    parsed: &'ast Parsed<Mod>,
    /// Validated UTF-8 (or byte-length-preserving repaired) source text.
    source: &'ast str,
    /// Source byte length for root span.
    source_len: Offset,
    /// Whether lexical tokens were requested for this file.
    demand: TokenDemand,
    /// ASDL child-field classifier.
    fields: &'ast F,
    /// Field-code encoder.
    nodes: &'ast G,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazy exact bitset of lexical token kinds present in `parsed.tokens()`.
    token_kinds: OnceCell<KindMask>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily resolved scope-aware qualified names keyed by `(start, end)` byte span.
    qualified: OnceCell<HashMap<(u32, u32), Box<str>>>,
    /// Lazily built Python LEGB scope and binding table.
    bindings: OnceCell<PyBindings>,
}

impl<'ast, I, F, G> RuffSyntaxTree<'ast, I, F, G> {
    /// Byte span of `node` (full source for root `ModModule`).
    fn node_span(&self, node: PyNode<'ast>) -> ByteSpan {
        match node.parent {
            ParentNode::Root => ByteSpan {
                start: Offset::from(0),
                end: self.source_len,
            },
            ParentNode::Node(_) => ByteSpan {
                start: Offset::from(node.ast.start().to_u32()),
                end: Offset::from(node.ast.end().to_u32()),
            },
        }
    }
}

impl<'ast, I, F, G> SyntaxTreeServicePort for RuffSyntaxTree<'ast, I, F, G>
where
    I: Instruments,
    F: NodeFieldsServicePort,
    G: NodeIndexServicePort,
{
    type Node = PyNode<'ast>;

    fn root(&self) -> Self::Node {
        let root_ast = match self.parsed.syntax() {
            Mod::Module(module) => AnyNodeRef::ModModule(module),
            Mod::Expression(expr) => AnyNodeRef::ModExpression(expr),
        };
        PyNode {
            ast: root_ast,
            parent: ParentNode::Root,
            field: Field::None,
            field_code: FieldCode::NO_FIELD,
            strings: StringContext::Formatted,
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let kind = schemas::node_kind(node.ast, node.strings);
        NodeFacts {
            kind: syntax_types::kind_bits(kind),
            field: node.field_code,
            tag: schemas::operator_tag(node.ast),
            span: self.node_span(node),
        }
    }

    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(node.ast, self.parsed.tokens())
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        schemas::push_children(self.fields, self.nodes, node, out);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        schemas::push_field_children(self.fields, self.nodes, node, field, out);
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        let start_len = out.len();
        let span = self.node_span(node);
        schemas::push_node_tokens(
            self.fields,
            self.nodes,
            node,
            self.parsed.tokens(),
            span,
            out,
        );
        if let TokenSelection::Only(mask) = selection {
            let mut write = start_len;
            for read in start_len..out.len() {
                if let Some(&tok) = out.get(read)
                    && mask.contains(tok.kind) == Flag::Raised
                {
                    if let Some(slot) = out.get_mut(write) {
                        *slot = tok;
                    }
                    write += 1;
                }
            }
            out.truncate(write);
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.instruments.measure(TreePoint::Fact.into(), || {
            if property == SyntaxProperty::QualifiedName {
                if !matches!(
                    node.ast,
                    AnyNodeRef::ExprName(_) | AnyNodeRef::ExprAttribute(_)
                ) {
                    return Ok(SyntaxValue::Absent);
                }
                let table = self
                    .qualified
                    .get_or_init(|| schemas::collect_qualified_names(self.parsed.syntax()));
                let span = self.node_span(node);
                return Ok(table
                    .get(&(u32::from(span.start), u32::from(span.end)))
                    .map_or(SyntaxValue::Absent, |name| {
                        SyntaxValue::Text(name.as_ref().into())
                    }));
            }
            if matches!(
                property,
                SyntaxProperty::BindingId
                    | SyntaxProperty::BindingKind
                    | SyntaxProperty::BindingState
                    | SyntaxProperty::BindingAccess
                    | SyntaxProperty::BindingReads
                    | SyntaxProperty::BindingValueReads
                    | SyntaxProperty::BindingDepth
                    | SyntaxProperty::BindingWrites
                    | SyntaxProperty::BindingDeclaration
                    | SyntaxProperty::ScopeId
            ) {
                let table = self
                    .bindings
                    .get_or_init(|| PyBindings::build(self.parsed.syntax()));
                return Ok(table.query(node.ast, self.node_span(node), property));
            }
            schemas::node_fact(node.ast, self.source, property)
        })
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if self.node_span(owner) == token.span {
            return self.fact(owner, property);
        }
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            return Flag::Lowered;
        }
        let mask = self.token_kinds.get_or_init(|| {
            let mut set = KindMask::empty();
            if !self.source.is_empty() {
                set.insert(syntax_types::kind_bits(
                    crate::domain::syntax::types::Kind::Extra(
                        crate::domain::extras::types::Extra::Whitespace,
                    ),
                ));
            }
            for tok in self.parsed.tokens() {
                set.insert(syntax_types::kind_bits(schemas::token_kind(tok.kind())));
            }
            set
        });
        mask.contains(kind)
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.parsed.tokens(), self.source)
            })
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl<I, F, G, C> SyntaxTreeSessionServicePort for RuffTreeSession<'_, I, F, G, C>
where
    I: Instruments,
    F: NodeFieldsServicePort,
    G: NodeIndexServicePort,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        _flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        let kit = &self.adapter.instruments;
        let bytes = <&[u8]>::from(source);
        let source_len =
            Offset::from(u32::try_from(bytes.len()).map_err(|_error| WalkError::Library)?);
        let text = schemas::readable(source);
        let utf8_valid = matches!(text, std::borrow::Cow::Borrowed(_));
        let options = schemas::parse_options(file, self.adapter.settings);
        let parsed = kit.measure(TreePoint::Parse.into(), || {
            ruff_python_parser::parse_unchecked(&text, options)
        });
        let accepted = if utf8_valid && parsed.errors().is_empty() {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        };
        let tree = RuffSyntaxTree {
            parsed: &parsed,
            source: &text,
            source_len,
            demand,
            fields: &self.adapter.fields,
            nodes: &self.adapter.nodes,
            instruments: kit,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
        };
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(accepted)
    }
}
