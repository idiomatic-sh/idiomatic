//! The `function` relation of the language: every `fn` item with a name, free or associated, nested or not, is a row.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{end, kind_bits, named, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Function, FunctionRow, Rows,
};

/// The reader implementing the `function` relation's rows.
pub(crate) struct FunctionItem;

impl RustFill for FunctionItem {
    type Relation = Function;

    ryo_language::fills! {
        method FunctionItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<FunctionRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let fn_kind = kind_bits(Kind::Node(Node::Fn));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != fn_kind {
                    continue;
                }
                let Some(name) = named(&tree, at) else {
                    continue;
                };
                rows.write(FunctionRow {
                    id: CellsService.node_id(tree.file, at),
                    name: FileViewService.cell(name, symbols, tree.source, words),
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
