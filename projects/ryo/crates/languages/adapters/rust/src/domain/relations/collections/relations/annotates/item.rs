//! The `annotates` relation of the language: the type each named parameter, function result and single-name `let`, `const` and `static` is annotated with, as written.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{end, kind_bits, start, written};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    Annotates, AnnotatesRow, ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _,
    ElementReadsService, Rows,
};

/// The reader implementing the `annotates` relation's rows.
pub(crate) struct AnnotatesItem;

impl RustFill for AnnotatesItem {
    type Relation = Annotates;

    ryo_language::fills! {
        method AnnotatesItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<AnnotatesRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::Fn)),
                kind_bits(Kind::Node(Node::ClosureExpr)),
                kind_bits(Kind::Node(Node::LetStmt)),
                kind_bits(Kind::Node(Node::Const)),
                kind_bits(Kind::Node(Node::Static)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                for annotated in BindingsService.annotations(&tree, at) {
                    let text = written(
                        &tree,
                        symbols,
                        start(&tree, annotated.annotation),
                        end(&tree, annotated.annotation),
                    );
                    rows.write(AnnotatesRow {
                        occurrence: CellsService.node_id(tree.file, annotated.annotation),
                        owner: CellsService.node_id(tree.file, annotated.owner),
                        annotation: FileViewService.cell(text, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, annotated.annotation),
                            end: end(&tree, annotated.annotation),
                        },
                    });
                }
            }
        }
    }
}
