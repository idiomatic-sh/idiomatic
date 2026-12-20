//! The `reference` relation of the language: every link and every image, with what it points at, resolved to a path of the run as an
//! import is (`[a](../guide.md#setup)` in `docs/a.md` points at `guide.md#setup`).

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{MarkdownFile, MarkerName, SectionedFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Kind, kind_bits};
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::NameText;
use ryo_language::Reference;
use ryo_language::ReferenceRow;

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

ryo_language::fills! {
    ReferenceItem<I, V: FileViewServicePort<Instruments = I>,    M: WalkedModelServicePort<I>> => Reference,
    file<'f>(MarkdownFile<'f>) |file, words, rows, _kit, owner| {
            let SectionedFile {
                sections,
                syntax,
                text,
                target_joined,
                target_parts,
            } = owner.model.sectioned(file);
            for held in [Node::Link, Node::LinkReference, Node::Image, Node::ImageReference] {
                for &id in &syntax.table[kind_bits(Kind::Node(held))] {
                    let MarkerName::Named(destination) = owner.view.named_by(&syntax, id) else {
                        continue;
                    };
                    owner.view.resolve_target(
                        syntax.path,
                        destination,
                        text,
                        target_joined,
                        target_parts,
                    );
                    rows.write(ReferenceRow {
                        occurrence: owner.view.node_cell(&syntax, id),
                        owner: owner.view.node_cell(&syntax, owner.model.owner(&syntax, sections, id)),
                        target: owner.view.word(words, NameText::from(text.0.as_str())),
                        file: syntax.file,
                        span: owner.view.span_at(&syntax, id),
                    });
                }
            }
    }
}
