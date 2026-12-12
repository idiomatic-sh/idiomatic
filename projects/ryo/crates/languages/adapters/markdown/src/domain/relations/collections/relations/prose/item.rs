//! The `prose` relation of the language: the text a reader reads, in runs: a paragraph, the title of a heading, a cell of a table, and
//! the text an item of a list holds itself. Its markup is joined, its code, math and raw HTML are masked.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{MarkdownWalk, SectionedFile};
use crate::domain::inline_prose::types::Wording;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_model::interface::WalkedModel as _;
use crate::domain::walked_model::service::WalkedModelService;
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::{NameText, Prose, ProseRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct ProseItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    ProseItem<I> => Prose, walk(MarkdownWalk<(), I>) |file, words, rows| {
        let SectionedFile {
            sections,
            syntax,
            text,
            ..
        } = WalkedModelService.sectioned(file);
        for held in [Node::Paragraph, Node::Heading, Node::ListItem, Node::TableCell] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                if WalkedProseService.has_words(&syntax, id) != Wording::Words {
                    continue;
                }
                WalkedProseService.run_text(&syntax, id, text);
                rows.write(ProseRow {
                    id: FileViewService.node_cell(&syntax, id),
                    owner: WalkedModelService.owner(&syntax, sections, id),
                    text: FileViewService.word(words, NameText::from(text.0.as_str())),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                });
            }
        }
    }
}
