//! Zero-copy `SyntaxTreeServicePort` implementation over `ra_ap_syntax::GreenNode`.

use super::constants::BOM;
use super::schemas;
use super::types::{GreenData, NodePosition, RaNode, RaTreeStorage};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types as syntax_types;
use core::cell::OnceCell;
use ra_ap_parser::{LexedStr, StrStep, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxTreeBuilder, TextSize};
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, RawComment, ScopedAnnotation, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Instruments, NameText, Offset, PointName, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};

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
    /// Lazily materialize file tokens on demand.
    Tokens,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily materialize scoped attribute annotations on demand.
    Annotations,
    /// Lazily resolve a single node-local language fact.
    Fact,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => concat!(module_path!(), ".storage").into(),
            TreePoint::Lex => concat!(module_path!(), ".lex").into(),
            TreePoint::Parse => concat!(module_path!(), ".parse").into(),
            TreePoint::BuildGreen => concat!(module_path!(), ".build_green").into(),
            TreePoint::Tokens => concat!(module_path!(), ".tokens").into(),
            TreePoint::Comments => concat!(module_path!(), ".comments").into(),
            TreePoint::Annotations => concat!(module_path!(), ".annotations").into(),
            TreePoint::Fact => concat!(module_path!(), ".fact").into(),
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
    /// Byte length of the leading UTF-8 BOM excluded from lexer offsets.
    bom: u32,
    /// Whether the consumer requested lexical tokens for this file.
    demand: TokenDemand,
    /// Grammar field classifier.
    fields: &'ast F,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized scoped attribute annotations in grammar order.
    annotations: OnceCell<Box<[ScopedAnnotation]>>,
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

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        schemas::push_children(self.fields, node, self.bom, out);
    }

    fn tokens(&self, node: Self::Node, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        let start = match node.position {
            NodePosition::Root => self.bom,
            NodePosition::Child => u32::from(node.start),
        };
        self.instruments.measure(TreePoint::Tokens.into(), || {
            schemas::push_tokens(node.green, start, out);
        });
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.instruments.measure(TreePoint::Fact.into(), || {
            schemas::node_fact(node.green, property)
        })
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.root, self.bom)
            })
        })
    }

    fn annotations(&self) -> &[ScopedAnnotation] {
        self.annotations.get_or_init(|| {
            self.instruments.measure(TreePoint::Annotations.into(), || {
                schemas::collect_annotations(self.root, self.bom)
            })
        })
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

        let lexed = kit.measure(TreePoint::Lex.into(), || {
            LexedStr::new(Edition::CURRENT, text)
        });
        let output = kit.measure(TreePoint::Parse.into(), || {
            TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT))
        });

        let (parsed, recovered, complete) = kit.measure(TreePoint::BuildGreen.into(), || {
            let mut builder = SyntaxTreeBuilder::default();
            let mut has_error = lexed.errors().next().is_some();
            let complete = lexed.intersperse_trivia(&output, &mut |step| match step {
                StrStep::Token { kind, text: lexeme } => builder.token(kind, lexeme),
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
            (builder.finish(), has_error, complete)
        });
        if !complete {
            return Err(WalkError::Library);
        }

        let root_syntax = parsed.syntax_node();
        drop(parsed);
        let green = root_syntax.green();
        let tree = RaSyntaxTree {
            root: green,
            bom,
            demand,
            fields: &self.adapter.fields,
            instruments: kit,
            comments: OnceCell::new(),
            annotations: OnceCell::new(),
        };
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(if recovered {
            SyntaxAcceptance::Rejected
        } else {
            SyntaxAcceptance::Accepted
        })
    }
}
