//! The `comment` relation of the language: every comment's content without its delimiters, and whether rustdoc reads it.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::syntax::service::{comment_text, documentation, end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, Comment, CommentRow, Dictionary, ElementReads, FillItem, Rows,
};

/// The reader implementing the `comment` relation's rows.
pub(crate) struct CommentItem<I, V, E, C> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Traversal and dictionary access for this file.
    view: V,
    /// Read syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
}

impl<I, V, E, C> CommentItem<I, V, E, C> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, view: V, elements: E, cells: C) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
        }
    }
}

impl<I: ryo_language::Instruments, V: FileViewServicePort, E: ElementReads, C: Cells> FillItem
    for CommentItem<I, V, E, C>
{
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Comment;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        rows: &mut impl Rows<CommentRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(CommentItem.fill)
            )),
            &[],
            || {
                let FileParts { tree, symbols, .. } = FileParts::from(file);
                let comment_kind = kind_bits(Kind::Token(Token::Comment));
                for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
                    if self.elements.kind_at(tree.elements, at) != comment_kind {
                        continue;
                    }
                    let text = comment_text(&tree, symbols, at);
                    rows.write(CommentRow {
                        id: self.cells.node_id(tree.file, at),
                        text: self.view.cell(text, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, at),
                            end: end(&tree, at),
                        },
                        doc: documentation(&tree, at),
                    });
                }
            },
        );
    }
}
