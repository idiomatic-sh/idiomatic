//! The `expression_shape` relation of the language: each node under the file's root and the class of nodes structurally equal to
//! it, from the file's shapes. The root is the file, which no other node equals.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_shapes::interface::RustShapes;
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::service::{end, is_token, kind_bits, start};
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::{
    ByteSpan, Cells, Dictionary, ElementReads, ExpressionShape, ExpressionShapeRow, FillItem,
    Missing, ReportText, Rows, ShapeClass, Shapes,
};

/// The reader implementing the `expression_shape` relation's rows; a tree the parser could not read completely gives none.
pub(crate) struct ExpressionShapeItem<I, V, H, E, C, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Traversal and dictionary access for this file.
    view: V,
    /// Structural index builder.
    shapes: H,
    /// Read syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Look up structural shape classes.
    classes: K,
}

impl<I, V, H, E, C, K> ExpressionShapeItem<I, V, H, E, C, K> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(
        instruments: I,
        view: V,
        shapes: H,
        elements: E,
        cells: C,
        classes: K,
    ) -> Self {
        Self {
            instruments,
            view,
            shapes,
            elements,
            cells,
            classes,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort,
    H: RustShapes,
    E: ElementReads,
    C: Cells,
    K: Shapes,
> FillItem for ExpressionShapeItem<I, V, H, E, C, K>
{
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = ExpressionShape;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        _words: &mut Dictionary<I>,
        rows: &mut impl Rows<ExpressionShapeRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ExpressionShapeItem.fill)
            )),
            &[],
            || {
                let FileParts {
                    tree,
                    symbols,
                    model,
                } = FileParts::from(file);
                let root_kind = kind_bits(Kind::Node(Node::SourceFile));
                for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
                    if self.elements.kind_at(tree.elements, at) != root_kind {
                        continue;
                    }
                    match self.shapes.prepare(&tree, model, symbols) {
                        Some(index) => {
                            for expression in self.elements.positions(tree.elements) {
                                if is_token(&tree, expression) != Leaf::Node || expression == at {
                                    continue;
                                }
                                let ShapeClass::Class(shape) =
                                    self.classes.shape_class_at(&index, expression)
                                else {
                                    continue;
                                };
                                rows.write(ExpressionShapeRow {
                                    id: self.cells.node_id(tree.file, expression),
                                    shape: self.cells.node_id(tree.file, shape),
                                    file: tree.file,
                                    span: ByteSpan {
                                        start: start(&tree, expression),
                                        end: end(&tree, expression),
                                    },
                                });
                            }
                        }
                        None => {
                            rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                        }
                    }
                }
            },
        );
    }
}
