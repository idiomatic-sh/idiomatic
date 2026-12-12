//! The `decorates` relation of the language: an attribute of the declaration it is on, by the path it names and the arguments it passes, in its place.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::{end, kind_bits, parent, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Decorates, DecoratesRow, Dictionary, ElementReads as _,
    ElementReadsService, Integer, Rows,
};

/// The reader implementing the `decorates` relation's rows.
pub(crate) struct DecoratesItem;

impl RustFill for DecoratesItem {
    type Relation = Decorates;

    ryo_language::fills! {
        method DecoratesItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<DecoratesRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let attr_kind = kind_bits(Kind::Node(Node::Attr));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != attr_kind {
                    continue;
                }
                let declaration = parent(&tree, at);
                if ScopesService.is_nameless_function(&tree, declaration) != Namelessness::Named {
                    continue;
                }
                let Some(target) = ReferencesService.attribute_target(&tree, symbols, at) else {
                    continue;
                };
                let ordinal = Integer::from(i64::from(u32::from(ReferencesService.attribute_ordinal(
                    &tree,
                    declaration,
                    at,
                ))));
                let arguments = ReferencesService.attribute_arguments(&tree, symbols, at);
                rows.write(DecoratesRow {
                    occurrence: CellsService.node_id(tree.file, at),
                    declaration: CellsService.node_id(tree.file, declaration),
                    ordinal,
                    target: FileViewService.cell(target, symbols, tree.source, words),
                    arguments: FileViewService.cell(arguments, symbols, tree.source, words),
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
