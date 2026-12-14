//! The `reference` relation of the language: every link and every image, with what it points at, resolved to a path of the run as an
//! import is (`[a](../guide.md#setup)` in `docs/a.md` points at `guide.md#setup`).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileViews, MarkdownFile, SectionedFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{NameText, Reference, ReferenceRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ReferenceItem<I> {
    /// Measuring kit bound once for this worker.
    instruments: I,
}

impl<I> ReferenceItem<I> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> FillItem for ReferenceItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = Reference;
    type File<'a> = MarkdownFile<'a, FileViews<I>, I>;

    ryo_language::fills! {
        method ReferenceItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let SectionedFile {
                sections,
                syntax,
                text,
                target_joined,
                target_parts,
            } = WalkedModelService.sectioned(file);
            for held in [Node::Link, Node::LinkReference, Node::Image, Node::ImageReference] {
                for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                    let Some(destination) = FileViewService.named_by(&syntax, id) else {
                        continue;
                    };
                    FileViewService.resolve_target(
                        syntax.path,
                        destination,
                        text,
                        target_joined,
                        target_parts,
                    );
                    rows.write(ReferenceRow {
                        occurrence: FileViewService.node_cell(&syntax, id),
                        owner: WalkedModelService.owner(&syntax, sections, id),
                        target: FileViewService.word(words, NameText::from(text.0.as_str())),
                        file: syntax.file,
                        span: FileViewService.span_at(&syntax, id),
                    });
                }
            }
        }
    }
}
