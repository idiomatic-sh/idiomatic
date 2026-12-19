//! The `expression_shape` relation of the language: each node under the file's root and the class of nodes structurally equal to
//! it, from the file's shapes. The root is the file, which no other node equals.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_shapes::interface::RustShapesServicePort;
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::types::{Kind, Leaf, kind_bits};
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;

use ryo_language::ExpressionShape;
use ryo_language::ExpressionShapeRow;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;

use ryo_language::Missing;
use ryo_language::ReportText;
use ryo_language::author::concepts::shapes::types::PreparedShapes;

use ryo_language::author::concepts::shapes::types::ShapeClass;

/// The reader implementing the `expression_shape` relation's rows; a tree the parser could not read completely gives none.
pub(super) struct ExpressionShapeItem<I, V, H, E, C> {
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
}

impl<I, V, H, E, C> ExpressionShapeItem<I, V, H, E, C> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, view: V, shapes: H, elements: E, cells: C) -> Self {
        Self {
            instruments,
            view,
            shapes,
            elements,
            cells,
        }
    }
}

ryo_language::fills! {
    ExpressionShapeItem<I, V: FileViewServicePort, H: RustShapesServicePort, E: ElementReads, C: Cells> => ExpressionShape,
    file<'f>(FileParts<'f>) |file, _words, rows, _kit, owner| {
        let FileParts {
            tree,
            symbols,
            model,
        } = FileParts::from(file);
        let root_kind = kind_bits(Kind::Node(Node::SourceFile));
        for at in owner.view.visited(tree.elements, VisitScope::OwnOnly) {
            if owner.elements.kind_at(tree.elements, at) != root_kind {
                continue;
            }
            match owner.shapes.prepare(&tree, model, symbols) {
                PreparedShapes::Ready(index) => {
                    for expression in owner.elements.positions(tree.elements) {
                        if Leaf::from(owner.elements.flags_at(tree.elements, expression)) != Leaf::Node || expression == at {
                            continue;
                        }
                        let ShapeClass::Class(shape) =
                            owner.shapes.class_at(&index, expression)
                        else {
                            continue;
                        };
                        rows.write(ExpressionShapeRow {
                            id: owner.cells.node_id(tree.file, expression),
                            shape: owner.cells.node_id(tree.file, shape),
                            file: tree.file,
                            span: ByteSpan {
                                start: owner.elements.start_at(tree.elements, expression),
                                end: owner.elements.end_at(tree.elements, expression),
                            },
                        });
                    }
                }
                PreparedShapes::IncompleteSyntax | PreparedShapes::Partial => {
                    rows.partial(ReportText::from(SHAPES_INCOMPLETE), Missing::Any);
                }
            }
        }

    }
}
