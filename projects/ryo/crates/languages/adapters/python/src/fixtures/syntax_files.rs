//! A walked file for the tests of the concepts that read one: the source walked into a table by the language's own walk, and the
//! typed nodes of a second parse numbered in the same order, which stand for the nodes the walk lends only inside a visit.

use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{AnyNodeRef, HasNodeIndex as _, InterpolatedStringElement, NodeIndex};
use ryo_language::{FileColumns, FileId, NameText, Position, SyntaxCompleteness};

/// The shared literal used to check worker row projections.
pub(crate) const PERCENT_LITERAL: &str = "'%s'\n";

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
pub(crate) fn outline(table: &FileColumns) -> (Vec<Position>, Vec<Position>) {
    let count = u32::try_from(usize::from(ryo_language::FileSummary::from(table).nodes))
        .unwrap_or(u32::MAX);
    let parents: Vec<Position> = (0..count)
        .map(|id| ryo_language::Element::from((table, Position::from(id))).parent)
        .collect();
    let ends: Vec<Position> = (0..count)
        .map(|id| ryo_language::Element::from((table, Position::from(id))).subtree_end)
        .collect();
    (parents, ends)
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
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let walked = SyntaxFixture::new(
        source,
        parsed.syntax(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        )),
    );
    read(&walked.file());
}

/// Walked storage that keeps syntax borrowed throughout a contract check.
pub(crate) struct SyntaxFixture<'a, T> {
    source: &'a str,
    table: T,
    nodes: Vec<AnyNodeRef<'a>>,
    parents: Vec<Position>,
    ends: Vec<Position>,
}

impl<'a, T: ryo_language::TreeRead> SyntaxFixture<'a, T> {
    /// Number the typed nodes in the same order as the production walk.
    pub(crate) fn new(source: &'a str, syntax: &'a ruff_python_ast::Mod, mut table: T) -> Self {
        let mut scratch = crate::inbound::use_cases::walk::use_case::PythonWalkScratch::default();
        let walk = super::contracts::walk();
        let walked = super::walking::walked(
            &walk,
            "module.py",
            source.as_bytes(),
            &mut table,
            &mut scratch,
        );
        assert!(walked.is_ok(), "the source is walked");
        let mut nodes = Vec::new();
        let mut numbering = Numbering(&mut nodes);
        numbering.visit_mod(syntax);
        let (parents, ends) = outline(table.as_ref());

        Self {
            source,
            table,
            nodes,
            parents,
            ends,
        }
    }

    /// Lend the complete tree to a single projection.
    pub(crate) fn file(&self) -> SyntaxFile<'_> {
        let Self {
            source,
            table,
            nodes,
            parents,
            ends,
        } = self;
        SyntaxFile {
            table: table.as_ref(),
            nodes,
            tree: TypedTree {
                segments: &[],
                parents,
                ends,
                nodes,
                annotations: BindingAnnotationTiming::Immediate,
                declarations: crate::domain::model::types::AnnotatedDeclarations::Unbound,
            },
            text: NameText::from(*source),
            file: FileId::from(0_u32),
            completeness: Wholeness {
                syntax: SyntaxCompleteness::Complete,
                lexical: SyntaxCompleteness::Complete,
            },
        }
    }
}

/// Return the first string literal in the numbered source.
pub(crate) fn literal_id(file: &SyntaxFile<'_>) -> Position {
    let place = file
        .nodes
        .iter()
        .position(|node| matches!(node, AnyNodeRef::ExprStringLiteral(_)))
        .expect("source literal");
    Position::from(u32::try_from(place).expect("fixture position"))
}

/// Build a token with a logical spelling distinct from the source span.
/// The lookup under test is selected independently of the writer used here.
pub(crate) fn decoded_literal() -> impl ryo_language::TreeRead {
    use ryo_language::{FileTrees as _, TreeRead as _, TreeWrite as _};
    let trees = ryo_language::testing::trees::factory::new(crate::fixtures::contract::QuietKit);
    let mut tree = trees.empty();
    let writer = tree.writer(ryo_language::Count::from(2_usize));
    writer.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
    writer.decoded_token(
        0_u16.into(),
        0_u16.into(),
        0_u32.into(),
        4_u32.into(),
        NameText::from("A"),
    );
    writer.leave_node(4_u32.into());
    let _published = writer.finished();
    tree
}
