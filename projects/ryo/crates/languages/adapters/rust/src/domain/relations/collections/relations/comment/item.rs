//! The `comment` relation of the language: every comment's content without its delimiters, and whether rustdoc reads it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::syntax::service::{comment_text, documentation, end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Comment, CommentRow, Dictionary, ElementReads as _,
    ElementReadsService, Rows,
};

/// The reader implementing the `comment` relation's rows.
pub(crate) struct CommentItem;

impl RustFill for CommentItem {
    type Relation = Comment;

    ryo_language::fills! {
        method CommentItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<CommentRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let comment_kind = kind_bits(Kind::Token(Token::Comment));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != comment_kind {
                    continue;
                }
                let text = comment_text(&tree, symbols, at);
                rows.write(CommentRow {
                    id: CellsService.node_id(tree.file, at),
                    text: FileViewService.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, at),
                        end: end(&tree, at),
                    },
                    doc: documentation(&tree, at),
                });
            }
        }
    }
}
