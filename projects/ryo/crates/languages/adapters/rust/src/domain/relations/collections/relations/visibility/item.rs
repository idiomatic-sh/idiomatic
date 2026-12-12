//! The `visibility` relation of the language: the visibility an item, a field or a variant is written with, as written.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{collapsed, end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use crate::domain::visibilities::interface::Visibilities as _;
use crate::domain::visibilities::service::VisibilitiesService;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService, Rows,
    Visibility, VisibilityRow,
};

/// The reader implementing the `visibility` relation's rows.
pub(crate) struct VisibilityItem;

impl RustFill for VisibilityItem {
    type Relation = Visibility;

    ryo_language::fills! {
        method VisibilityItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<VisibilityRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let vis_kind = kind_bits(Kind::Node(Node::Visibility));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != vis_kind {
                    continue;
                }
                for declaration in VisibilitiesService.visible(&tree, at) {
                    let text = collapsed(&tree, symbols, at);
                    rows.write(VisibilityRow {
                        occurrence: CellsService.node_id(tree.file, at),
                        declaration: CellsService.node_id(tree.file, declaration),
                        text: FileViewService.cell(text, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, at),
                            end: end(&tree, at),
                        },
                    });
                }
            }
        }
    }
}
