//! The `string_literal` relation of the language: every piece of code, in a line of text or a block of its own, as the library
//! decoded it, in its place. Markdown has no other literal: its text is prose, and code is the one text it holds as written.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::MarkdownWalk;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::walked_prose::interface::WalkedProse as _;
use crate::domain::walked_prose::service::WalkedProseService;
use ryo_language::{Flag, NameText, StringLiteral, StringLiteralRow, TreeRead as _};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct StringLiteralItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    StringLiteralItem<I> => StringLiteral, walk(MarkdownWalk<(), I>) |file, words, rows| {
        let syntax = file.syntax;
        for held in [Node::InlineCode, Node::Code] {
            for &id in syntax.table.ids_of_kind(kind_bits(Kind::Node(held))) {
                WalkedProseService.code_text(&syntax, id, file.text);
                rows.write(StringLiteralRow {
                    occurrence: FileViewService.node_cell(&syntax, id),
                    owner: FileViewService.node_cell(&syntax, FileViewService.parent(&syntax, id)),
                    value: FileViewService.word(words, NameText::from(file.text.0.as_str())),
                    file: syntax.file,
                    span: FileViewService.span_at(&syntax, id),
                    import: Flag::Lowered,
                });
            }
        }
    }
}
