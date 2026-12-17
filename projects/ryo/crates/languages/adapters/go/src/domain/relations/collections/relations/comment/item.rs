//! The `comment` relation of the language: every comment, line or general, with its text without the delimiters, and whether `go/doc`
//! reads it as documentation.

use crate::domain::file_view::types::GoFile;
use crate::domain::file_view::types::WalkWords;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::syntax::types::{Kind, kind_bits};
use crate::domain::tokens::types::Token;
use ryo_language::Comment;
use ryo_language::Element;
use ryo_language::RelationsItem;
/// The reader the `parse` contract hands the `comment` relation to, which reads its rows from a file's tree.
pub(super) struct CommentItem<I, R> {
    /// Worker recorder.
    instruments: I,
    /// Bound domain reader.
    reader: R,
}
impl<I, R> CommentItem<I, R> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, reader: R) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

ryo_language::fills! {
    CommentItem<I,R:GoNamesServicePort> => Comment, file<'f>(GoFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Comment as RelationsItem>::Row;
            let tree = file.tree;
            let words = WalkWords::from((words,&mut *file.scratch));
            for &at in &tree.table[kind_bits(Kind::Token(Token::Comment))] {
                rows.write(Row {
                    id: owner.reader.node(&tree, at),
                    text: owner.reader.comment_text(&tree, &words, at),
                    file: tree.file,
                    span: Element::from((tree.table,at)).span,
                    doc: owner.reader.documentation(&tree, at),
                });
            }
    }
}
