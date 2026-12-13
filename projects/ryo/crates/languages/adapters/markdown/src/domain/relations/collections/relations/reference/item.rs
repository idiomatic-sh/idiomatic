//! The `reference` relation of the language: every link and every image, with what it points at, resolved to a path of the run as an
//! import is (`[a](../guide.md#setup)` in `docs/a.md` points at `guide.md#setup`).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{MarkdownFile, SectionedFile};
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use ryo_language::{NameText, Reference, ReferenceRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ReferenceItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    ReferenceItem<I> => Reference, file('f, MarkdownFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        let SectionedFile {
            sections,
            syntax,
            text,
            target_joined,
            target_parts,
        } = readers.sections().sectioned(file);
        for held in [Node::Link, Node::LinkReference, Node::Image, Node::ImageReference] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                let Some(destination) = readers.view().named_by(&syntax, id) else {
                    continue;
                };
                readers.view().resolve_target(
                    syntax.path,
                    destination,
                    text,
                    target_joined,
                    target_parts,
                );
                rows.write(ReferenceRow {
                    occurrence: readers.view().node_cell(&syntax, id),
                    owner: readers.sections().owner(&syntax, sections, id),
                    target: readers.view().word(words, NameText::from(text.0.as_str())),
                    file: syntax.file,
                    span: readers.view().span_at(&syntax, id),
                });
            }
        }
    }
}
