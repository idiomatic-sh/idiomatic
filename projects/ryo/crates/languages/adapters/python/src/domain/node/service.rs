//! The `node` service: implementation of `NodeServicePort` over a walked file.
use super::interface::{
    InterpolationServicePort, NodeIndexServicePort, NodeServicePort, WriteNodeServicePort,
};
use super::types::{NodePosition, Numbered, SyntaxFile, TypedIndex, TypedNodes, WalkedAstView};
use crate::domain::extras::types::Extra as TypedExtra;
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::nodes::types::Node as TypedNode;
use crate::domain::syntax::constants::{EVERYTHING, IDENTIFIERS_INCOMPLETE};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{
    AnyNodeRef, HasNodeIndex as _, InterpolatedStringElement, Mod, ModExpression,
};
use ryo_language::ByteSpan;
use ryo_language::CellWord;
use ryo_language::CellsServicePort;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Identifier;
use ryo_language::IdentifierRow;
use ryo_language::Instruments;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::types::SyntaxCompleteness;

/// `field` for a token that is an operator of an expression, none for a bracket, a comma and trivia.
const fn operator_field(named: Token, field: Field) -> Field {
    if matches!(
        named,
        Token::Lpar
            | Token::Rpar
            | Token::Lsqb
            | Token::Rsqb
            | Token::Lbrace
            | Token::Rbrace
            | Token::Comma
            | Token::Comment
            | Token::Newline
            | Token::Nl
            | Token::Indent
            | Token::Dedent
    ) {
        Field::None
    } else {
        field
    }
}

/// The `node` concept's implementation.
#[derive(Clone, Copy, Debug)]
pub(super) struct NodeService<C, I, V = (), O = ()> {
    /// Worker recorder for identifier projection.
    instruments: I,
    /// Bound spelling policy for the current identifier pass.
    spelling: V,
    /// Current visitor or row destination.
    output: O,
    /// Cell policy selected by the same worker that writes the rows.
    cells: C,
}
impl<C, I: Instruments> NodeService<C, I> {
    /// Retain the selected cell policy for keyed lookups and emitted ids.
    pub(super) const fn new(cells: C, instruments: I) -> Self {
        Self {
            cells,
            instruments,
            spelling: (),
            output: (),
        }
    }
}

impl<C: CellsServicePort, I: Instruments> NodeIndexServicePort for NodeService<C, I> {
    fn index_of(&self, position: Position) -> Count {
        Count::from(usize::try_from(u32::from(position)).unwrap_or(usize::MAX))
    }

    fn field_code(&self, field: Field) -> FieldCode {
        FieldCode::from(field)
    }
}

impl<C: CellsServicePort + Clone, I: Instruments> NodeServicePort for NodeService<C, I> {
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn id_of<'t>(&self, node: impl Into<AnyNodeRef<'t>>) -> NodePosition {
        NodePosition::from(node.into().node_index().load().as_u32().map(Position::from))
    }

    fn table_id(&self, segments: &[EmbeddedSite], place: Position) -> Position {
        let after = segments.partition_point(|segment| segment.first <= place);
        after
            .checked_sub(1_usize)
            .and_then(|within| segments.get(within))
            .map_or(place, |segment| {
                Position::from(
                    u32::from(segment.root)
                        .saturating_add(u32::from(place).saturating_sub(u32::from(segment.first))),
                )
            })
    }

    fn place_of_id(&self, tree: TypedTree<'_, '_>, id: Position) -> NodePosition {
        let after = tree.segments.partition_point(|segment| segment.root <= id);
        let place = after
            .checked_sub(1_usize)
            .and_then(|within| tree.segments.get(within))
            .map_or(id, |segment| {
                Position::from(
                    u32::from(segment.first)
                        .saturating_add(u32::from(id).saturating_sub(u32::from(segment.root))),
                )
            });
        NodePosition::from(
            (usize::from(self.index_of(place)) < tree.nodes.len()
                && self.table_id(tree.segments, place) == id)
                .then_some(place),
        )
    }

    fn keyed_id(&self, file: FileId, key: CellWord) -> NodePosition {
        let id = self.cells.node_position(NodeId::from(u64::from(key)));
        NodePosition::from(
            (u64::from(self.cells.node_id(file, id)) == u64::from(key)).then_some(id),
        )
    }

    fn keyed_place(&self, file: FileId, tree: TypedTree<'_, '_>, key: CellWord) -> NodePosition {
        let NodePosition::Present(id) = self.keyed_id(file, key) else {
            return NodePosition::Absent;
        };
        self.place_of_id(tree, id)
    }

    fn keyed_node(&self, file: &SyntaxFile<'_>, key: CellWord) -> NodePosition {
        NodePosition::from(
            Option::from(self.keyed_id(file.file, key))
                .filter(|id| usize::from(self.index_of(*id)) < file.nodes.len()),
        )
    }

    fn own_end(&self, file: &SyntaxFile<'_>) -> Position {
        file.tree.segments.first().map_or_else(
            || {
                Position::from(
                    u32::try_from(usize::from(FileSummary::from(file.table).elements))
                        .unwrap_or(u32::MAX),
                )
            },
            |segment| segment.root,
        )
    }

    fn node_at<'f>(&self, file: &SyntaxFile<'f>, id: Position) -> FoundNode<'f> {
        FoundNode::from(file.nodes.get(usize::from(self.index_of(id))).copied())
    }

    #[cfg(test)]
    fn typed_nodes<'f>(
        &self,
        file: &SyntaxFile<'f>,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, C, I> {
        file.nodes.iter().enumerate().map(|(index, node)| Numbered {
            id: Position::from(u32::try_from(index).unwrap_or(u32::MAX)),
            node: *node,
        })
    }

    fn nodes_of_kind<'f>(
        &self,
        file: &SyntaxFile<'f>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, C, I> {
        let nodes = file.nodes;
        let reader = self.clone();
        file.table[syntax_types::kind_bits(kind)]
            .iter()
            .filter_map(move |id| {
                nodes
                    .get(usize::from(reader.index_of(*id)))
                    .map(|node| Numbered {
                        id: *id,
                        node: *node,
                    })
            })
    }

    fn semantic_node<'f>(&self, file: &SyntaxFile<'f>, id: Position) -> FoundNode<'f> {
        let NodePosition::Present(place) = self.place_of_id(file.tree, id) else {
            return FoundNode::Absent;
        };
        FoundNode::from(
            file.tree
                .nodes
                .get(usize::from(self.index_of(place)))
                .copied(),
        )
    }

    fn semantic_nodes_of_kind<'f>(
        &self,
        file: &SyntaxFile<'f>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, C, I> {
        let syntax = *file;
        let reader = self.clone();
        syntax.table[syntax_types::kind_bits(kind)]
            .iter()
            .filter_map(move |&id| {
                Option::from(reader.semantic_node(&syntax, id)).map(|node| Numbered { id, node })
            })
    }

    fn span_at(&self, file: &SyntaxFile<'_>, id: Position) -> ByteSpan {
        let span = Element::from((file.table, id)).span;
        ByteSpan {
            start: span.start,
            end: span.end,
        }
    }

    fn node_cell(&self, file: &SyntaxFile<'_>, id: Position) -> NodeId {
        self.cells.node_id(file.file, id)
    }

    fn text_between<'f>(&self, file: &SyntaxFile<'f>, start: Offset, end: Offset) -> NameText<'f> {
        let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        NameText::from(<&str>::from(file.text).get(from..to).unwrap_or_default())
    }

    fn written<'f>(&self, file: &SyntaxFile<'f>, id: Position) -> NameText<'f> {
        let span = Element::from((file.table, id)).span;
        self.text_between(file, span.start, span.end)
    }

    fn token_field(&self, parent: AnyNodeRef<'_>, kind: TokenKind, named: Token) -> Field {
        if matches!(parent, AnyNodeRef::ExprName(_)) && named == Token::Name {
            Field::Id
        } else if matches!(
            parent,
            AnyNodeRef::ExprUnaryOp(_)
                | AnyNodeRef::ExprBinOp(_)
                | AnyNodeRef::StmtAugAssign(_)
                | AnyNodeRef::ExprBoolOp(_)
        ) {
            operator_field(named, Field::Op)
        } else if matches!(parent, AnyNodeRef::ExprCompare(_)) {
            operator_field(named, Field::Ops)
        } else if (matches!(
            parent,
            AnyNodeRef::ExprStringLiteral(_)
                | AnyNodeRef::ExprBytesLiteral(_)
                | AnyNodeRef::ExprNumberLiteral(_)
                | AnyNodeRef::ExprBooleanLiteral(_)
                | AnyNodeRef::ExprNoneLiteral(_)
                | AnyNodeRef::ExprEllipsisLiteral(_)
                | AnyNodeRef::InterpolatedStringLiteralElement(_)
        ) && !matches!(
            named,
            Token::Lpar | Token::Rpar | Token::Nl | Token::Comment
        )) || (matches!(parent, AnyNodeRef::PatternMatchSingleton(_))
            && named == Token::Name)
        {
            Field::Value
        } else if matches!(parent, AnyNodeRef::InterpolatedElement(_)) && named == Token::Name {
            Field::Conversion
        } else if matches!(parent, AnyNodeRef::StmtImportFrom(_))
            && matches!(named, Token::Dot | Token::Ellipsis)
        {
            Field::Level
        } else if matches!(parent, AnyNodeRef::Comprehension(_)) && kind == TokenKind::Async {
            Field::IsAsync
        } else {
            Field::None
        }
    }

    fn scope_id(&self, file: &SyntaxFile<'_>, scope_of: &[Position], id: Position) -> Position {
        Option::from(self.place_of_id(file.tree, id))
            .and_then(|place| scope_of.get(usize::from(self.index_of(place))))
            .map_or(Position::from(0_u32), |&place| {
                self.table_id(file.tree.segments, place)
            })
    }

    type Traversal<'a, 't, V: SourceOrderVisitor<'t> + 'a>
        = NodeService<&'a Self, &'a I, (), &'a mut V>
    where
        Self: 'a;
    type Writer<'a, V: NameBatchServicePort + 'a, O: Rows<IdentifierRow> + 'a>
        = NodeService<&'a Self, &'a I, &'a V, &'a mut O>
    where
        Self: 'a;
    fn collect_mod_nodes<'t>(&self, module: &'t Mod, nodes: &mut TypedNodes<'t>) {
        let mut collector = NodeService {
            cells: &self.cells,
            instruments: &self.instruments,
            spelling: (),
            output: &mut nodes.0,
        };
        collector.visit_mod(module);
    }

    fn collect_expr_nodes<'t>(&self, exprs: &'t [ModExpression], nodes: &mut TypedNodes<'t>) {
        let mut collector = NodeService {
            cells: &self.cells,
            instruments: &self.instruments,
            spelling: (),
            output: &mut nodes.0,
        };
        for expr in exprs {
            collector.visit_expr(&expr.body);
        }
    }

    fn index_ast<'t>(&self, ast: WalkedAstView<'t>) -> TypedIndex<'t> {
        let mut nodes = Vec::with_capacity(usize::from(ast.node_count));
        let mut collector = NodeService {
            cells: &self.cells,
            instruments: &self.instruments,
            spelling: (),
            output: &mut nodes,
        };
        if let Some(module) = ast.module {
            collector.visit_mod(module);
        }
        for expr in ast.embedded {
            collector.visit_expr(&expr.body);
        }
        debug_assert_eq!(
            nodes.len(),
            usize::from(ast.node_count),
            "lazy NodeService::index_ast traversal diverged from WalkState node_count"
        );
        TypedIndex { nodes }
    }
}

impl<'t, C, I> SourceOrderVisitor<'t> for NodeService<&C, &I, (), &mut Vec<AnyNodeRef<'t>>> {
    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        let cells = self.cells;
        let instruments = self.instruments;
        NodeService {
            cells,
            instruments,
            spelling: (),
            output: self,
        }
        .visit_element(interpolated_string_element);
    }

    fn enter_node(&mut self, node: AnyNodeRef<'t>) -> TraversalSignal {
        self.output.push(node);
        TraversalSignal::Traverse
    }
}

impl<'a, W: NodeServicePort<Recorder = I>, I, V> From<(&'a W, &'a mut V)>
    for NodeService<&'a W, &'a I, (), &'a mut V>
{
    fn from((worker, visitor): (&'a W, &'a mut V)) -> Self {
        Self {
            cells: worker,
            instruments: worker.instruments(),
            spelling: (),
            output: visitor,
        }
    }
}
impl<'a, W: NodeServicePort<Recorder = I>, I, V, O> From<(&'a W, &'a V, &'a mut O)>
    for NodeService<&'a W, &'a I, &'a V, &'a mut O>
{
    fn from((worker, spelling, output): (&'a W, &'a V, &'a mut O)) -> Self {
        Self {
            cells: worker,
            instruments: worker.instruments(),
            spelling,
            output,
        }
    }
}
impl<'t, N, I, V: SourceOrderVisitor<'t>> InterpolationServicePort<'t>
    for NodeService<&N, &I, (), &mut V>
{
    fn visit_element(&mut self, element: &'t InterpolatedStringElement) {
        let visitor = &mut *self.output;
        let InterpolatedStringElement::Interpolation(interpolation) = element else {
            source_order::walk_interpolated_string_element(visitor, element);
            return;
        };
        let node = AnyNodeRef::from(element);
        if visitor.enter_node(node).is_traverse() {
            visitor.visit_expr(&interpolation.expression);
            if let Some(spec) = &interpolation.format_spec {
                let spec_node = AnyNodeRef::from(spec.as_ref());
                if visitor.enter_node(spec_node).is_traverse() {
                    for part in &spec.elements {
                        visitor.visit_interpolated_string_element(part);
                    }
                }
                visitor.leave_node(spec_node);
            }
        }
        visitor.leave_node(node);
    }
}
impl<I: Instruments, N: NodeServicePort, Voc: NameBatchServicePort, O: Rows<IdentifierRow>>
    WriteNodeServicePort for NodeService<&N, &I, &Voc, &mut O>
{
    fn identifier_rows(&mut self, syntax: &SyntaxFile<'_>, words: &mut Dictionary) {
        /// One row of the relation.
        type Row = <Identifier as RelationsItem>::Row;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(IdentifierWriter.identifier_rows)
        )));
        if syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
            self.output
                .partial(ReportText::from(IDENTIFIERS_INCOMPLETE), Missing::Any);
        } else {
            for kind in [
                Kind::Node(TypedNode::Name),
                Kind::Extra(TypedExtra::Identifier),
            ] {
                for Numbered { id, node } in self.cells.nodes_of_kind(syntax, kind) {
                    // An identifier with no name is the parser's stand-in for a missing one, and `*` is no name.
                    let name = if let AnyNodeRef::ExprName(name) = node {
                        name.id.as_str()
                    } else if let AnyNodeRef::Identifier(identifier) = node {
                        identifier.id.as_str()
                    } else {
                        continue;
                    };
                    if name.is_empty() || name == EVERYTHING {
                        continue;
                    }
                    self.output.write(Row {
                        id: self.cells.node_cell(syntax, id),
                        name: self.spelling.word(words, NameText::from(name)),
                        file: syntax.file,
                        span: self.cells.span_at(syntax, id),
                    });
                }
            }
            // Names in embedded segments (the expression of a string read as a type), which the
            // table's list by kind does not hold: each by its place after the file's own nodes.
            let tree = syntax.tree;
            let first = tree.segments.first().map_or(tree.nodes.len(), |segment| {
                usize::from(self.cells.index_of(segment.first))
            });
            for (place, node) in tree.nodes.iter().enumerate().skip(first) {
                let name = if let AnyNodeRef::ExprName(name) = node {
                    name.id.as_str()
                } else if let AnyNodeRef::Identifier(identifier) = node {
                    identifier.id.as_str()
                } else {
                    continue;
                };
                if name.is_empty() || name == EVERYTHING {
                    continue;
                }
                let id = self.cells.table_id(
                    tree.segments,
                    Position::from(u32::try_from(place).unwrap_or(u32::MAX)),
                );
                self.output.write(Row {
                    id: self.cells.node_cell(syntax, id),
                    name: self.spelling.word(words, NameText::from(name)),
                    file: syntax.file,
                    span: self.cells.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
