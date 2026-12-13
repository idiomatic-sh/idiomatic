//! The `expression_shape` relation of the language: each node under the file's root and the class of nodes structurally equal to
//! it, from the file's shapes. The root is the file, which no other node equals.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_shapes::interface::RustShapes;
use crate::domain::syntax::constants::SHAPES_INCOMPLETE;
use crate::domain::syntax::service::{end, is_token, kind_bits, start};
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    ExpressionShape, ExpressionShapeRow, Missing, ReportText, Rows, ShapeClass, Shapes as _,
    ShapesService as KernelShapesService,
};

/// The reader implementing the `expression_shape` relation's rows; a tree the parser could not read completely gives none.
pub(crate) struct ExpressionShapeItem;

impl RustFill for ExpressionShapeItem {
    type Relation = ExpressionShape;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<ExpressionShapeItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method ExpressionShapeItem => view;
        fn fill(
            file: &mut RustFile<'_, impl RustShapes>,
            _words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<ExpressionShapeRow>,
        ) {
            let shapes = file.shapes;
            let FileParts {
                tree,
                symbols,
                model,
            } = view.split(file);
            let root_kind = kind_bits(Kind::Node(Node::SourceFile));
            for at in view.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != root_kind {
                    continue;
                }
                match shapes.prepare(&tree, model, symbols) {
                    Some(index) => {
                        for expression in ElementReadsService.positions(tree.elements) {
                            if is_token(&tree, expression) != Leaf::Node || expression == at {
                                continue;
                            }
                            let ShapeClass::Class(shape) =
                                KernelShapesService.shape_class_at(&index, expression)
                            else {
                                continue;
                            };
                            rows.write(ExpressionShapeRow {
                                id: CellsService.node_id(tree.file, expression),
                                shape: CellsService.node_id(tree.file, shape),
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
        }
    }
}
