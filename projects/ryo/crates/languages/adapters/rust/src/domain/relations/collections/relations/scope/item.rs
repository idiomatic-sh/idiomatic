//! The `scope` relation of the language: the module of a file, the modules, `impl`s, traits and functions in it, each with the scope that
//! encloses it; the module of the file encloses itself.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService, Rows,
    Scope, ScopeRow,
};

/// The reader implementing the `scope` relation's rows.
pub(crate) struct ScopeItem;

impl RustFill for ScopeItem {
    type Relation = Scope;

    ryo_language::fills! {
        method ScopeItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, _words: &mut Dictionary, rows: &mut impl Rows<ScopeRow>) {
            let FileParts { tree, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::SourceFile)),
                kind_bits(Kind::Node(Node::Module)),
                kind_bits(Kind::Node(Node::Impl)),
                kind_bits(Kind::Node(Node::Trait)),
                kind_bits(Kind::Node(Node::Fn)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                if ScopesService.is_nameless_function(&tree, at) != Namelessness::Named {
                    continue;
                }
                let enclosing = ScopesService.enclosing_scope(&tree, at);
                rows.write(ScopeRow {
                    parent: CellsService.node_id(tree.file, enclosing),
                    child: CellsService.node_id(tree.file, at),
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
