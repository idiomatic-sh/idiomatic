//! The `reference` relation of the language: a path used where it is not declared, by the name it writes.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use crate::domain::references::types::Usage;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Reference, ReferenceRow, Rows,
};

/// The reader implementing the `reference` relation's rows.
pub(crate) struct ReferenceItem;

impl RustFill for ReferenceItem {
    type Relation = Reference;

    ryo_language::fills! {
        method ReferenceItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<ReferenceRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let path_kind = kind_bits(Kind::Node(Node::Path));
            for at in FileViewService.visited(tree.elements, VisitScope::WithExpansions) {
                if ElementReadsService.kind_at(tree.elements, at) != path_kind {
                    continue;
                }
                if ReferencesService.is_written_use(&tree, at) != Usage::Written {
                    continue;
                }
                let Some(target) = ReferencesService.name(&tree, symbols, at) else {
                    continue;
                };
                let owner = ScopesService.owner(&tree, at);
                rows.write(ReferenceRow {
                    occurrence: CellsService.node_id(tree.file, at),
                    owner: FileViewService.cell(owner, symbols, tree.source, words),
                    target: FileViewService.cell(target, symbols, tree.source, words),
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
