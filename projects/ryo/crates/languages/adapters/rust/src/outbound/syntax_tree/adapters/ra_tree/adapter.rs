//! Zero-copy `SyntaxTreeServicePort` implementation over `ra_ap_syntax::GreenNode`.

use super::constants::BOM;
use super::schemas;
use super::types::{GreenData, NodePosition, RaNode, RaTreeStorage};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::cell::OnceCell;
use ra_ap_parser::{LexedStr, StrStep, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxTreeBuilder, TextSize};
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitor, SyntaxTreeServicePort,
};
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

/// Measurement points owned by `ra_tree`.
enum TreePoint {
    /// Allocate worker-local storage.
    Storage,
    /// Lex source bytes via `ra_ap_parser::LexedStr`.
    Lex,
    /// Parse grammar events via `ra_ap_parser::TopEntryPoint`.
    Parse,
    /// Construct immutable Rowan `GreenNode` without `RedNode` shadow copies.
    BuildGreen,
    /// Lazily materialize file comments on demand.
    Comments,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => concat!(module_path!(), ".storage").into(),
            TreePoint::Lex => concat!(module_path!(), ".lex").into(),
            TreePoint::Parse => concat!(module_path!(), ".parse").into(),
            TreePoint::BuildGreen => concat!(module_path!(), ".build_green").into(),
            TreePoint::Comments => concat!(module_path!(), ".comments").into(),
        }
    }
}

/// Zero-shadow-tree Rust syntax-tree adapter.
#[derive(Debug)]
pub(super) struct RaTreeAdapter<I, F> {
    /// Measuring kit injected at link time.
    instruments: I,
    /// Grammar field-role classifier injected by the provider.
    fields: F,
}

impl<I: Instruments, F> RaTreeAdapter<I, F> {
    /// Bind the adapter to the provider's instruments and field classifier.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }

    /// Allocate worker-local scratch with measured accounting.
    pub(super) fn allocate_storage(&self) -> RaTreeStorage {
        self.instruments
            .measure(TreePoint::Storage.into(), RaTreeStorage::default)
    }
}

/// Bound per-worker session lending one borrowed `RaSyntaxTree` per file.
pub(super) struct RaTreeSession<'a, I, F, C> {
    /// Owning adapter with instruments and field classifier.
    adapter: &'a RaTreeAdapter<I, F>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable storage.
    _storage: &'a mut RaTreeStorage,
}

impl<'a, I, F, C> From<(&'a RaTreeAdapter<I, F>, &'a mut C, &'a mut RaTreeStorage)>
    for RaTreeSession<'a, I, F, C>
{
    fn from(
        (adapter, consumer, storage): (&'a RaTreeAdapter<I, F>, &'a mut C, &'a mut RaTreeStorage),
    ) -> Self {
        Self {
            adapter,
            consumer,
            _storage: storage,
        }
    }
}

/// Read-only pure language-fact view over one borrowed Rowan `GreenNodeData`.
pub(super) struct RaSyntaxTree<'ast, I, F> {
    /// Borrowed immutable root `GreenNodeData`.
    root: &'ast GreenData,
    /// Borrowed repaired UTF-8 source text aligned with token byte offsets.
    source: &'ast str,
    /// Byte length of the leading UTF-8 BOM excluded from lexer offsets.
    bom: u32,
    /// Whether the consumer requested lexical tokens for this file.
    demand: TokenDemand,
    /// Grammar field classifier.
    fields: &'ast F,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Exact bitset of lexical token kinds observed while building the green tree.
    token_kinds: KindMask,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily resolved scope-aware qualified names keyed by `(start, end)` byte span.
    qualified: OnceCell<HashMap<(u32, u32), Box<str>>>,
}

impl<'ast, I, F> RaSyntaxTree<'ast, I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    /// Byte end offset of `node` accounting for optional root BOM.
    fn node_end(&self, node: RaNode<'ast>) -> u32 {
        let len = u32::from(node.green.text_len());
        match node.position {
            NodePosition::Root => self.bom.saturating_add(len),
            NodePosition::Child => u32::from(node.start).saturating_add(len),
        }
    }
}

impl<'ast, I, F> SyntaxTreeServicePort for RaSyntaxTree<'ast, I, F>
where
    I: Instruments,
    F: FieldsServicePort,
{
    type Node = RaNode<'ast>;

    fn root(&self) -> Self::Node {
        RaNode {
            green: self.root,
            start: Offset::from(0),
            field: FieldCode::NO_FIELD,
            ordinal: 0,
            position: NodePosition::Root,
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let raw_kind = schemas::raw_kind(node.green.kind().0);
        let kind = schemas::kind_of(raw_kind);
        let tag = schemas::node_tag(self.fields, node.green, raw_kind, kind);
        NodeFacts {
            kind: syntax_types::kind_bits(kind),
            field: node.field,
            tag,
            span: ByteSpan {
                start: node.start,
                end: Offset::from(self.node_end(node)),
            },
        }
    }

    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(self.fields, node, self.bom)
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        schemas::push_children(self.fields, node, self.bom, out);
    }

    fn field_child(
        &self,
        node: Self::Node,
        field: FieldCode,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::FieldChild<Self::Node> {
        schemas::single_field_child(self.fields, node, self.bom, field)
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        schemas::push_field_children(self.fields, node, self.bom, field, out);
    }

    fn walk_preorder<V: PreorderVisitor<Self::Node>>(
        &self,
        visitor: &mut V,
    ) -> Result<(), WalkError> {
        schemas::walk_green_preorder(self.fields, self.root(), self.bom, visitor)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        let start_len = out.len();
        schemas::push_tokens(self.fields, node, self.bom, out);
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
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                schemas::raw_kind(node.green.kind().0),
                ra_ap_syntax::SyntaxKind::PATH_EXPR
                    | ra_ap_syntax::SyntaxKind::PATH_TYPE
                    | ra_ap_syntax::SyntaxKind::PATH
            ) {
                return Ok(SyntaxValue::Absent);
            }
            let map = self
                .qualified
                .get_or_init(|| schemas::collect_qualified_names(self.root, self.bom));
            let span = (u32::from(node.start), self.node_end(node));
            return Ok(map.get(&span).map_or(SyntaxValue::Absent, |text| {
                SyntaxValue::Text(text.as_ref().into())
            }));
        }
        schemas::node_fact(node.green, property)
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(schemas::token_fact(self.source, token, property))
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            Flag::Lowered
        } else {
            self.token_kinds.contains(kind)
        }
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.root, self.bom)
            })
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Kind(syntax_types::kind_bits(Kind::Node(Node::Attr)))
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl<I, F, C> SyntaxTreeSessionServicePort for RaTreeSession<'_, I, F, C>
where
    I: Instruments,
    F: FieldsServicePort,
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
        let valid = ValidatedSource::from(source);
        let repaired = schemas::repaired(&valid, bytes.len());
        let text = repaired.0.strip_prefix(BOM).unwrap_or(&repaired.0);
        let bom =
            u32::try_from(repaired.0.len() - text.len()).map_err(|_error| WalkError::Library)?;
        if text.starts_with('#') && text.len() >= 2 && !text.is_char_boundary(2) {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(bom),
                end: Offset::from(bom.saturating_add(1)),
            });
            return Ok(SyntaxAcceptance::Rejected);
        }
        if has_malformed_frontmatter_boundary(text) {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(bom),
                end: Offset::from(bom.saturating_add(3)),
            });
            return Ok(SyntaxAcceptance::Rejected);
        }

        let lexed = kit.measure(TreePoint::Lex.into(), || {
            LexedStr::new(Edition::CURRENT, text)
        });
        let output = kit.measure(TreePoint::Parse.into(), || {
            TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT))
        });

        let (parsed, recovered, complete, token_kinds) =
            kit.measure(TreePoint::BuildGreen.into(), || {
                let mut builder = SyntaxTreeBuilder::default();
                let mut has_error = lexed.errors().next().is_some();
                let mut kinds = KindMask::empty();
                let complete = lexed.intersperse_trivia(&output, &mut |step| match step {
                    StrStep::Token { kind, text: lexeme } => {
                        kinds.insert(syntax_types::kind_bits(schemas::kind_of(kind)));
                        builder.token(kind, lexeme);
                    }
                    StrStep::Enter { kind } => builder.start_node(kind),
                    StrStep::Exit => builder.finish_node(),
                    StrStep::Error { msg, pos } => {
                        has_error = true;
                        builder.error(
                            msg.to_owned(),
                            TextSize::new(u32::try_from(pos).unwrap_or(u32::MAX)),
                        );
                    }
                });
                (builder.finish(), has_error, complete, kinds)
            });
        if !complete {
            return Err(WalkError::Library);
        }

        if recovered {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let root_syntax = parsed.syntax_node();
        drop(parsed);
        let green = root_syntax.green();
        let tree = RaSyntaxTree {
            root: green,
            source: &repaired.0,
            bom,
            demand,
            fields: &self.adapter.fields,
            instruments: kit,
            token_kinds,
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
        };
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Detect malformed Rust frontmatter inputs whose `-` line triggers `ra_ap_parser`'s byte-2 slice bug.
fn has_malformed_frontmatter_boundary(mut text: &str) -> bool {
    if text.starts_with("#!") {
        let Some((_, rest)) = text.split_once('\n') else {
            return false;
        };
        text = rest;
    }
    loop {
        let trimmed = text.trim_start_matches([' ', '\t', '\r']);
        if let Some(rest) = trimmed.strip_prefix('\n') {
            text = rest;
        } else {
            text = trimmed;
            break;
        }
    }
    if !text.starts_with("---") {
        return false;
    }
    text.lines()
        .skip(1)
        .any(|line| line.starts_with('-') && line.len() >= 2 && !line.is_char_boundary(2))
}
