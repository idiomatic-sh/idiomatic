//! The `attribute_path` relation of the language: every path an attribute writes, a meta's path or a path written in an attribute's
//! token tree, as the name it is written as.

use crate::domain::attribute_paths::interface::AttributePaths as _;
use crate::domain::attribute_paths::service::AttributePathsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{end, kind_bits, last_descendant, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    AttributePath, AttributePathRow, ByteSpan, Cells as _, CellsService, Dictionary,
    ElementReads as _, ElementReadsService, Position, Rows,
};

/// The reader implementing the `attribute_path` relation's rows.
pub(crate) struct AttributePathItem;

impl RustFill for AttributePathItem {
    type Relation = AttributePath;

    fn fill(
        file: &mut RustFile<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<AttributePathRow>,
    ) {
        let FileParts { tree, symbols } = FileViewService.split(file);
        let attr_kind = kind_bits(Kind::Node(Node::Attr));
        let path_kind = kind_bits(Kind::Node(Node::Path));
        let token_tree_kind = kind_bits(Kind::Node(Node::TokenTree));
        let own_end =
            u32::try_from(ElementReadsService.positions(tree.elements).count()).unwrap_or(u32::MAX);
        let mut cursor = 0_u32;
        while cursor < own_end {
            let attr = Position::from(cursor);
            if ElementReadsService.kind_at(tree.elements, attr) != attr_kind {
                cursor = cursor.saturating_add(1_u32);
                continue;
            }
            let subtree_last =
                u32::from(last_descendant(&tree, attr)).min(own_end.saturating_sub(1_u32));
            for inner in cursor.saturating_add(1_u32)..=subtree_last {
                let at = Position::from(inner);
                let bits = ElementReadsService.kind_at(tree.elements, at);
                if bits != path_kind && bits != token_tree_kind {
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
            cursor = subtree_last.saturating_add(1_u32);
        }
    }
}
