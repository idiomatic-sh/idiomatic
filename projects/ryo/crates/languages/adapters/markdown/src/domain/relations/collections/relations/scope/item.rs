//! The `scope` relation of the language: the document, which encloses itself, and a section under the section that holds it, the
//! document's for the outermost, as far as the next heading as shallow or shallower.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, MarkdownFile, SectionedFile};
use crate::domain::model::types::Scoped;
use crate::domain::model::{interface::Model as _, service::ModelService};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use ryo_language::{ByteSpan, Scope, ScopeRow, TreeRead as _};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ScopeItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ScopeItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for ScopeItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Scope;
    type File<'a> = MarkdownFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let SectionedFile {
                sections,
                syntax,
                ..
            } = WalkedModelService.sectioned(file);
            let roots = syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Root)));
            let headings = syntax.table.ids_of_kind(kind_bits(Kind::Node(Node::Heading)));
            ModelService::new(kit).visit_scopes(sections, roots, headings, |id, scope| match scope {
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
            });
        }
    }
}
