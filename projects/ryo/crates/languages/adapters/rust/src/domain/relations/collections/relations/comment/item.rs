//! The `comment` relation of the language: every comment's content without its delimiters, and whether rustdoc reads it.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Comment, CommentRow, Dictionary, Rows};

/// The reader implementing the `comment` relation's rows.
pub(crate) struct CommentItem;

impl RustFill for CommentItem {
    type Relation = Comment;
}

impl<I: ryo_language::Instruments, V: ReadFile, W> RustFillRows<CommentItem>
    for FileViewService<I, V, W>
{
    ryo_language::fills! {
        method CommentItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<CommentRow>) {
            let FileParts { tree, symbols, .. } = view.split(file);
            let syntax = view.syntax();
            let comment_kind = kind_bits(Kind::Token(Token::Comment));
            for at in view.visited(tree.elements, VisitScope::OwnOnly) {
                if view.element_kind(tree.elements, at) != comment_kind {
                    continue;
                }
                let text = syntax.comment_text(&tree, symbols, at);
                rows.write(CommentRow {
                    id: syntax.node_id(&tree, at),
                    text: view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: syntax.start(&tree, at),
                        end: syntax.end(&tree, at),
                    },
                    doc: syntax.documentation(&tree, at),
                });
            }
        }
    }
}
