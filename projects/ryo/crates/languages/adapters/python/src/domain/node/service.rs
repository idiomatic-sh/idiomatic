//! The `node` service: implementation of `NodeServicePort` over a walked file.

use super::interface::{NodeIndexServicePort, NodeServicePort};
use super::types::{NodeCollector, Numbered, SyntaxFile, TypedIndex, WalkedAst};
use crate::domain::extras::types::Extra as TypedExtra;
use crate::domain::labels::interface::Labels as _;
use crate::domain::labels::service::LabelsService;
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use crate::domain::node_categories::interface::NodeCategories as _;
use crate::domain::node_categories::service::NodeCategoriesService;
use crate::domain::nodes::types::Category;
use crate::domain::nodes::types::Node as TypedNode;
use crate::domain::syntax::constants::{EVERYTHING, IDENTIFIERS_INCOMPLETE};
use crate::domain::syntax::service::{kind_bits, kind_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::{
    SourceOrderVisitor, TraversalSignal, walk_interpolated_string_element,
};
use ruff_python_ast::{AnyNodeRef, HasNodeIndex as _, InterpolatedStringElement};
use ryo_language::{
    ByteSpan, CellWord, Cells as _, CellsService, Count, Dictionary, FieldCode, FileId,
    Intern as _, NameText, NodeId, Offset, Position, Symbol, TextBytes, TreeRead as _,
};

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
pub(crate) struct NodeService;

impl NodeIndexServicePort for NodeService {
    fn index_of(&self, position: Position) -> Count {
        Count::from(usize::try_from(u32::from(position)).unwrap_or(usize::MAX))
    }

    fn field_code(&self, field: Field) -> FieldCode {
        FieldCode::from(u16::from(LabelsService.field_bits(field)))
    }
}

impl NodeServicePort for NodeService {
    type Children<'i, I: ryo_language::Instruments + 'i> = NodeCategoriesService<'i, I>;
    fn children<'i, I>(&self, instruments: &'i I) -> Self::Children<'i, I>
    where
        I: ryo_language::Instruments,
    {
        NodeCategoriesService::new(instruments)
    }

    type Writer<'i, I: ryo_language::Instruments + 'i> =
        super::types::IdentifierWriter<'i, I, Self>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::IdentifierWriter {
            nodes: *self,
            instruments,
        }
    }

    fn id_of<'t>(&self, node: impl Into<AnyNodeRef<'t>>) -> Option<Position> {
        node.into().node_index().load().as_u32().map(Position::from)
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

    fn place_of_id(&self, tree: TypedTree<'_, '_>, id: Position) -> Option<Position> {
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
        (usize::from(self.index_of(place)) < tree.nodes.len()
            && self.table_id(tree.segments, place) == id)
            .then_some(place)
    }

    fn keyed_id(&self, file: FileId, key: CellWord) -> Option<Position> {
        let id = CellsService.node_position(NodeId::from(u64::from(key)));
        (u64::from(CellsService.node_id(file, id)) == u64::from(key)).then_some(id)
    }

    fn keyed_place(
        &self,
        file: FileId,
        tree: TypedTree<'_, '_>,
        key: CellWord,
    ) -> Option<Position> {
        let id = self.keyed_id(file, key)?;
        self.place_of_id(tree, id)
    }

    fn keyed_node(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: CellWord,
    ) -> Option<Position> {
        self.keyed_id(file.file, key)
            .filter(|id| usize::from(self.index_of(*id)) < file.nodes.len())
    }

    fn own_end(&self, file: &SyntaxFile<'_, impl ryo_language::Instruments>) -> Position {
        file.tree.segments.first().map_or_else(
            || {
                Position::from(
                    u32::try_from(usize::from(file.table.element_count())).unwrap_or(u32::MAX),
                )
            },
            |segment| segment.root,
        )
    }

    fn node_at<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        id: Position,
    ) -> Option<AnyNodeRef<'f>> {
        file.nodes.get(usize::from(self.index_of(id))).copied()
    }

    #[cfg(test)]
    fn typed_nodes<'f, K>(
        &self,
        file: &SyntaxFile<'f, K>,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, K>
    where
        K: ryo_language::Instruments,
    {
        file.nodes.iter().enumerate().map(|(index, node)| Numbered {
            id: Position::from(u32::try_from(index).unwrap_or(u32::MAX)),
            node: *node,
        })
    }

    fn nodes_of_kind<'f, K>(
        &self,
        file: &SyntaxFile<'f, K>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, K>
    where
        K: ryo_language::Instruments,
    {
        let nodes = file.nodes;
        let reader = *self;
        file.table
            .ids_of_kind(kind_bits(kind))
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

    fn semantic_node<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        id: Position,
    ) -> Option<AnyNodeRef<'f>> {
        let place = self.place_of_id(file.tree, id)?;
        file.tree
            .nodes
            .get(usize::from(self.index_of(place)))
            .copied()
    }

    fn semantic_nodes_of_kind<'f, K>(
        &self,
        file: &SyntaxFile<'f, K>,
        kind: Kind,
    ) -> impl Iterator<Item = Numbered<'f>> + use<'f, K>
    where
        K: ryo_language::Instruments,
    {
        let syntax = *file;
        let reader = *self;
        syntax
            .table
            .ids_of_kind(kind_bits(kind))
            .iter()
            .filter_map(move |&id| {
                reader
                    .semantic_node(&syntax, id)
                    .map(|node| Numbered { id, node })
            })
    }

    fn span_at(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> ByteSpan {
        let span = file.table.span_of(id);
        ByteSpan {
            start: span.start,
            end: span.end,
        }
    }

    fn node_cell(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> NodeId {
        CellsService.node_id(file.file, id)
    }

    fn text_between<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> NameText<'f> {
        let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        NameText::from(<&str>::from(file.text).get(from..to).unwrap_or_default())
    }

    fn written<'f>(
        &self,
        file: &SyntaxFile<'f, impl ryo_language::Instruments>,
        id: Position,
    ) -> NameText<'f> {
        let span = file.table.span_of(id);
        self.text_between(file, span.start, span.end)
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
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

    fn scope_id(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        scope_of: &[Position],
        id: Position,
    ) -> Position {
        self.place_of_id(file.tree, id)
            .and_then(|place| scope_of.get(usize::from(self.index_of(place))))
            .map_or(Position::from(0_u32), |&place| {
                self.table_id(file.tree.segments, place)
            })
    }

    fn visit_element<'a, V>(&self, visitor: &mut V, element: &'a InterpolatedStringElement)
    where
        V: SourceOrderVisitor<'a>,
    {
        visit_element_inner(visitor, element);
    }

    fn collect_mod_nodes<'t>(
        &self,
        module: &'t ruff_python_ast::Mod,
        nodes: &mut Vec<AnyNodeRef<'t>>,
    ) {
        let mut collector = NodeCollector { nodes };
        collector.visit_mod(module);
    }

    fn collect_expr_nodes<'t>(
        &self,
        exprs: &'t [ruff_python_ast::ModExpression],
        nodes: &mut Vec<AnyNodeRef<'t>>,
    ) {
        let mut collector = NodeCollector { nodes };
        for expr in exprs {
            collector.visit_expr(&expr.body);
        }
    }

    fn index_ast<'t>(&self, ast: &'t WalkedAst<'_>) -> TypedIndex<'t> {
        let mut nodes = Vec::with_capacity(usize::from(ast.node_count));
        let mut collector = NodeCollector { nodes: &mut nodes };
        if let Some(module) = &ast.module {
            collector.visit_mod(module);
        }
        for expr in &ast.embedded {
            collector.visit_expr(&expr.body);
        }
        debug_assert_eq!(
            nodes.len(),
            usize::from(ast.node_count),
            "lazy NodeCollector traversal diverged from Walker node_count"
        );
        TypedIndex { nodes }
    }
}

impl<'t> SourceOrderVisitor<'t> for NodeCollector<'t, '_> {
    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        visit_element_inner(self, interpolated_string_element);
    }

    fn enter_node(&mut self, node: AnyNodeRef<'t>) -> TraversalSignal {
        self.nodes.push(node);
        TraversalSignal::Traverse
    }
}

/// Visits an element of an f-string or a t-string as the library does, with an interpolation's
/// format spec entered as the `JoinedStr` node it represents.
fn visit_element_inner<'a, V>(visitor: &mut V, element: &'a InterpolatedStringElement)
where
    V: SourceOrderVisitor<'a>,
{
    let InterpolatedStringElement::Interpolation(interpolation) = element else {
        walk_interpolated_string_element(visitor, element);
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

impl<I: ryo_language::Instruments, N: NodeServicePort> super::interface::WriteNode
    for super::types::IdentifierWriter<'_, I, N>
{
    fn identifier_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::IdentifierRow>,
    ) {
        /// One row of the relation.
        type Row = <ryo_language::Identifier as ryo_language::RelationsItem>::Row;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(IdentifierWriter.identifier_rows)
            )));
        if syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(IDENTIFIERS_INCOMPLETE),
                ryo_language::Missing::Any,
            );
        } else {
            for kind in [
                Kind::Node(TypedNode::Name),
                Kind::Extra(TypedExtra::Identifier),
            ] {
                for Numbered { id, node } in self.nodes.nodes_of_kind(syntax, kind) {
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
                    rows.write(Row {
                        id: self.nodes.node_cell(syntax, id),
                        name: self.nodes.word(words, NameText::from(name)),
                        file: syntax.file,
                        span: self.nodes.span_at(syntax, id),
                    });
                }
            }
            // Names in embedded segments (the expression of a string read as a type), which the
            // table's list by kind does not hold: each by its place after the file's own nodes.
            let tree = syntax.tree;
            let first = tree.segments.first().map_or(tree.nodes.len(), |segment| {
                usize::from(self.nodes.index_of(segment.first))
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
                let id = self.nodes.table_id(
                    tree.segments,
                    Position::from(u32::try_from(place).unwrap_or(u32::MAX)),
                );
                rows.write(Row {
                    id: self.nodes.node_cell(syntax, id),
                    name: self.nodes.word(words, NameText::from(name)),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(mark, &[]);
    }
}

impl<I: ryo_language::Instruments> super::interface::ExpressionChildren
    for NodeCategoriesService<'_, I>
{
    fn expressions_of(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> impl Iterator<Item = Position> {
        let table = file.table;
        table.children_of(id).iter().copied().filter(move |&child| {
            matches!(kind_of(table.kind_of(child)), Kind::Node(node) if self.category(node) == Category::Expression)
        })
    }
}
