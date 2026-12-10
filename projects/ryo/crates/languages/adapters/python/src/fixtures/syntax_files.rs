//! A walked file for the tests of the concepts that read one: the source walked into a table by the language's own walk, and the
//! typed nodes of a second parse numbered in the same order, which stand for the nodes the walk lends only inside a visit.

use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{AnyNodeRef, HasNodeIndex as _, InterpolatedStringElement, NodeIndex};
use ryo_language::{FileId, FileTree, NameText, Position, SyntaxCompleteness, TreeRead as _};

/// The visitor that numbers the nodes as the walk does: in the order it opens them, a format spec entered as the node it is.
struct Numbering<'n, 't>(&'n mut Vec<AnyNodeRef<'t>>);

impl<'t> SourceOrderVisitor<'t> for Numbering<'_, 't> {
    fn enter_node(&mut self, node: AnyNodeRef<'t>) -> TraversalSignal {
        let id = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
        node.node_index().set(NodeIndex::from(id));
        self.0.push(node);
        TraversalSignal::Traverse
    }

    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        let InterpolatedStringElement::Interpolation(interpolation) = interpolated_string_element
        else {
            ruff_python_ast::visitor::source_order::walk_interpolated_string_element(
                self,
                interpolated_string_element,
            );
            return;
        };
        if self
            .enter_node(AnyNodeRef::from(interpolated_string_element))
            .is_traverse()
        {
            self.visit_expr(&interpolation.expression);
            if let Some(spec) = &interpolation.format_spec
                && self
                    .enter_node(AnyNodeRef::from(spec.as_ref()))
                    .is_traverse()
            {
                for part in &spec.elements {
                    self.visit_interpolated_string_element(part);
                }
            }
        }
    }
}

/// The parent of each node of a finished table and where its subtree ends, by id: what the walk lends beside its typed nodes.
pub(crate) fn outline(table: &FileTree) -> (Vec<Position>, Vec<Position>) {
    let count = u32::try_from(usize::from(table.node_count())).unwrap_or(u32::MAX);
    let parents: Vec<Position> = (0..count)
        .map(|id| table.parent_of(Position::from(id)))
        .collect();
    let ends: Vec<Position> = (0..count)
        .map(|id| table.subtree_end_of(Position::from(id)))
        .collect();
    (parents, ends)
}

/// What the walk writes of the model for `nodes` (with their `parents` and subtree `ends`), each read in id order as the walk
/// reads it as it opens (`lexical::opened`); no name token codes.
pub(crate) fn names_of(
    nodes: &[AnyNodeRef<'_>],
    parents: &[Position],
    ends: &[Position],
) -> crate::domain::model_lexical::types::WalkNames {
    let mut names = crate::domain::model_lexical::types::WalkNames::default();
    for at in 0..u32::try_from(nodes.len()).unwrap_or(u32::MAX) {
        ModelLexicalService.opened(
            &mut names.lexical,
            &mut names.names,
            nodes,
            parents,
            ends,
            Position::from(at),
        );
    }
    names
}

/// Walks `source` and hands `read` the walked file.
///
/// # Panics
///
/// When the source is not walked or the parser refuses it: a test's source is Python the parser reads.
pub(crate) fn with_file<F>(source: &str, read: &mut F)
where
    F: FnMut(&SyntaxFile<'_>),
{
    let mut table = FileTree::default();
    let mut scratch = crate::inbound::use_cases::walk::use_case::PythonWalkScratch::default();
    let walk = super::contracts::walk();
    let walked = super::walking::walked(
        &walk,
        "module.py",
        source.as_bytes(),
        &[],
        &mut table,
        &mut scratch,
    );
    assert!(walked.is_ok(), "the source is walked");
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let mut nodes = Vec::new();
    let mut numbering = Numbering(&mut nodes);
    numbering.visit_mod(parsed.syntax());
    let (parents, ends) = outline(&table);
    let named = names_of(&nodes, &parents, &ends);
    read(&SyntaxFile {
        table: &table,
        nodes: &nodes,
        tree: TypedTree {
            segments: &[],
            parents: &parents,
            ends: &ends,
            nodes: &nodes,
            annotations: BindingAnnotationTiming::Immediate,
            declarations: crate::domain::model::types::AnnotatedDeclarations::Unbound,
            named: &named,
        },
        text: NameText::from(source),
        file: FileId::from(0_u32),
        completeness: Wholeness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },
    });
}
