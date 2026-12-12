//! The `inherits` relation of the language: a supertrait a trait requires, and a trait an `impl` implements, for whatever type.

use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{end, has_child, kind, kind_bits, start};
use crate::domain::syntax::types::{Kind, Offspring};
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Inherits, InheritsRow, Rows,
};

/// The reader implementing the `inherits` relation's rows.
pub(crate) struct InheritsItem;

impl RustFill for InheritsItem {
    type Relation = Inherits;

    ryo_language::fills! {
        method InheritsItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<InheritsRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::Trait)),
                kind_bits(Kind::Node(Node::Impl)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                if kind(&tree, at) == Kind::Node(Node::Trait) {
                    if has_child(&tree, at, Kind::Node(Node::Name)) != Offspring::Has {
                        continue;
                    }
                    for raw_bound in DeclarationsService.supertrait_bounds(&tree, at) {
                        let Some(bound) = DeclarationsService.supertrait(&tree, symbols, raw_bound)
                        else {
                            continue;
                        };
                        rows.write(InheritsRow {
                            occurrence: CellsService.node_id(tree.file, bound.contract),
                            declaration: CellsService.node_id(tree.file, at),
                            target: FileViewService.cell(bound.target, symbols, tree.source, words),
                            file: tree.file,
                            span: ByteSpan {
                                start: start(&tree, bound.contract),
                                end: end(&tree, bound.contract),
                            },
                        });
                    }
                } else {
                    let Some(implemented) = DeclarationsService.implementation(&tree, symbols, at)
                    else {
                        continue;
                    };
                    rows.write(InheritsRow {
                        occurrence: CellsService.node_id(tree.file, implemented.contract),
                        declaration: CellsService.node_id(tree.file, implemented.declaration),
                        target: FileViewService.cell(implemented.target, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, implemented.contract),
                            end: end(&tree, implemented.contract),
                        },
                    });
                }
            }
        }
    }
}
