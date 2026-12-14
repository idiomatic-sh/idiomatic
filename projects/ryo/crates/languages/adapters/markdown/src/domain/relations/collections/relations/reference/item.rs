//! The `reference` relation of the language: every link and every image, with what it points at, resolved to a path of the run as an
//! import is (`[a](../guide.md#setup)` in `docs/a.md` points at `guide.md#setup`).

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{MarkdownFile, SectionedFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{NameText, Reference, ReferenceRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(super) struct ReferenceItem<I, V, M> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
    /// Worker-bound model operations.
    model: M,
}

impl<I, V, M> ReferenceItem<I, V, M> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V, model: M) -> Self {
        Self {
            instruments,
            view,
            model,
        }
    }
}

impl<I, V, M> FillItem for ReferenceItem<I, V, M>
where
    I: Instruments,
    V: FileViewServicePort<I>,
    M: WalkedModelServicePort<I>,
{
    type Instruments = I;
    type Relation = Reference;
    type File<'a> = MarkdownFile<'a, I>;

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
            } = self.model.sectioned(file);
            for held in [Node::Link, Node::LinkReference, Node::Image, Node::ImageReference] {
                for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                    let Some(destination) = self.view.named_by(&syntax, id) else {
                        continue;
                    };
                    self.view.resolve_target(
                        syntax.path,
                        destination,
                        text,
                        target_joined,
                        target_parts,
                    );
                    rows.write(ReferenceRow {
                        occurrence: self.view.node_cell(&syntax, id),
                        owner: self.view.node_cell(&syntax, self.model.owner(&syntax, sections, id)),
                        target: self.view.word(words, NameText::from(text.0.as_str())),
                        file: syntax.file,
                        span: self.view.span_at(&syntax, id),
                    });
                }
            }
        }
    }
}
