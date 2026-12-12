//! The `resolves` relation of the language: each type written as a path of one name, with the declaration, import or type parameter
//! that binds the name where it is written.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::resolutions::interface::Resolutions as _;
use crate::domain::resolutions::service::ResolutionsService;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Resolves, ResolvesRow, Rows,
};

/// The reader implementing the `resolves` relation's rows.
pub(crate) struct ResolvesItem;

impl RustFill for ResolvesItem {
    type Relation = Resolves;

    ryo_language::fills! {
        method ResolvesItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<ResolvesRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let path_type_kind = kind_bits(Kind::Node(Node::PathType));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != path_type_kind {
                    continue;
                }
                let Some(name) = ResolutionsService.plain_type_name(&tree, at) else {
                    continue;
                };
                let Some(definition) = ResolutionsService.binding_of(&tree, at, name) else {
                    continue;
                };
                let owner = ResolutionsService.holder(&tree, at);
                rows.write(ResolvesRow {
                    occurrence: CellsService.node_id(tree.file, at),
                    owner: FileViewService.cell(owner, symbols, tree.source, words),
                    name: FileViewService.cell(name, symbols, tree.source, words),
                    definition: CellsService.node_id(tree.file, definition),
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
