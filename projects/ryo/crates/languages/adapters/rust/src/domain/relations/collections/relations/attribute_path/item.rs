//! The `attribute_path` relation of the language: every path an attribute writes, a meta's path or a path written in an attribute's
//! token tree, as the name it is written as.

use crate::domain::attribute_paths::interface::AttributePaths as _;
use crate::domain::attribute_paths::service::AttributePathsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    AttributePath, AttributePathRow, ByteSpan, Cells as _, CellsService, Dictionary,
    ElementReads as _, ElementReadsService, Rows,
};

/// The reader implementing the `attribute_path` relation's rows.
pub(crate) struct AttributePathItem;

impl RustFill for AttributePathItem {
    type Relation = AttributePath;

    ryo_language::fills! {
        method AttributePathItem;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary,
            rows: &mut impl Rows<AttributePathRow>,
        ) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::Path)),
                kind_bits(Kind::Node(Node::TokenTree)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                for path in AttributePathsService.written_paths(&tree, at) {
                    let name = AttributePathsService.path_name(&tree, symbols, path);
                    rows.write(AttributePathRow {
                        id: CellsService.node_id(tree.file, path.first),
                        name: FileViewService.cell(name, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, path.first),
                            end: end(&tree, path.last),
                        },
                    });
                }
            }
        }
    }
}
