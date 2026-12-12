//! The `scope` relation of the language: the document, which encloses itself, and a section under the section that holds it, the
//! document's for the outermost, as far as the next heading as shallow or shallower.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{MarkdownWalk, SectionedFile};
use crate::domain::model::types::Scoped;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use ryo_language::{ByteSpan, Scope, ScopeRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ScopeItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    ScopeItem<I> => Scope, walk(MarkdownWalk<(), I>) |file, _words, rows| {
        let SectionedFile {
            sections,
            syntax,
            ..
        } = WalkedModelService.sectioned(file);
        for held in [Node::Root, Node::Heading] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                match WalkedModelService.scoped(&syntax, sections, id) {
                    Scoped::Document => rows.write(ScopeRow {
                        parent: FileViewService.node_cell(&syntax, id),
                        child: FileViewService.node_cell(&syntax, id),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                    }),
                    Scoped::Section(section) => rows.write(ScopeRow {
                        parent: FileViewService.node_cell(&syntax, section.parent),
                        child: FileViewService.node_cell(&syntax, id),
                        file: syntax.file,
                        span: ByteSpan {
                            start: FileViewService.span_at(&syntax, id).start,
                            end: section.end,
                        },
                    }),
                    Scoped::Nothing => {}
                }
            }
        }
    }
}
