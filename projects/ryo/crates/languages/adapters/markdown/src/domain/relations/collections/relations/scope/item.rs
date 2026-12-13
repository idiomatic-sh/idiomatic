//! The `scope` relation of the language: the document, which encloses itself, and a section under the section that holds it, the
//! document's for the outermost, as far as the next heading as shallow or shallower.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{MarkdownFile, SectionedFile};
use crate::domain::model::interface::Model as _;
use crate::domain::model::types::Scoped;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use ryo_language::{ByteSpan, Scope, ScopeRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ScopeItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    ScopeItem<I> => Scope, file('f, MarkdownFile<'f, I>) readers(readers: ReadFile) |file, _words, rows| {
        let SectionedFile {
            sections,
            syntax,
            ..
        } = readers.sections().sectioned(file);
        let roots = syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Root)));
        let headings = syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Heading)));
        readers.scopes().visit_scopes(sections, roots, headings, |id, scope| match scope {
            Scoped::Document => rows.write(ScopeRow {
                parent: readers.view().node_cell(&syntax, id),
                child: readers.view().node_cell(&syntax, id),
                file: syntax.file,
                span: readers.view().span_at(&syntax, id),
            }),
            Scoped::Section(section) => rows.write(ScopeRow {
                parent: readers.view().node_cell(&syntax, section.parent),
                child: readers.view().node_cell(&syntax, id),
                file: syntax.file,
                span: ByteSpan {
                    start: readers.view().span_at(&syntax, id).start,
                    end: section.end,
                },
            }),
            Scoped::Nothing => {}
        });
    }
}
