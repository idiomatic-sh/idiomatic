//! Derive borrowed Rust syntax rows while the caller consumes them.
use super::interface::SyntaxRowsServicePort;
use super::types::CommentBody;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    BLOCK_CLOSE, BLOCK_OPEN, EMPTY_BLOCK, INCOMPLETE_IMPACT, INNER_BLOCK_DOC, INNER_LINE_DOC,
    LINE_OPEN, OUTER_BLOCK_DOC, OUTER_LINE_DOC, PARSE_PHASE, PLAIN_BLOCK_PREFIX, PLAIN_LINE_PREFIX,
    UNSPECIFIED_CODE,
};
use crate::domain::syntax::{service::kind_bits, types::Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, ChildOrdinal, CommentRow, Dictionary, ElementReads, Flag, Instruments,
    NameText, SyntaxErrorRow,
};

/// Strip delimiters and classify documentation with the same rustdoc exceptions.
pub(super) fn comment(source: NameText<'_>) -> CommentBody<'_> {
    let raw = <&str>::from(source);
    if raw.starts_with(PLAIN_LINE_PREFIX) {
        return CommentBody {
            text: NameText::from(raw.strip_prefix(LINE_OPEN).unwrap_or(raw)),
            doc: Flag::Lowered,
        };
    }
    if let Some(text) = raw
        .strip_prefix(OUTER_LINE_DOC)
        .or_else(|| raw.strip_prefix(INNER_LINE_DOC))
    {
        return CommentBody {
            text: NameText::from(text),
            doc: Flag::Raised,
        };
    }
    if let Some(text) = raw.strip_prefix(LINE_OPEN) {
        return CommentBody {
            text: NameText::from(text),
            doc: Flag::Lowered,
        };
    }
    let plain = raw.starts_with(PLAIN_BLOCK_PREFIX) || raw == EMPTY_BLOCK;
    let (body, doc) = match raw
        .strip_prefix(OUTER_BLOCK_DOC)
        .or_else(|| raw.strip_prefix(INNER_BLOCK_DOC))
    {
        Some(text) if !plain => (text, Flag::Raised),
        _ => (raw.strip_prefix(BLOCK_OPEN).unwrap_or(raw), Flag::Lowered),
    };
    CommentBody {
        text: NameText::from(body.strip_suffix(BLOCK_CLOSE).unwrap_or(body)),
        doc,
    }
}

/// Reads syntax rows with the worker's traversal, cell encoding and recorder.
#[derive(Clone, Debug)]
pub(super) struct SyntaxRowsService<I, V, E, C> {
    /// Worker recorder.
    instruments: I,
    /// Traverse the file and translate symbols.
    view: V,
    /// Read the parsed tree.
    elements: E,
    /// Encode identifiers.
    cells: C,
}

impl<I: Instruments, V, E, C> SyntaxRowsService<I, V, E, C> {
    /// Bind the selected readers for this worker.
    pub(super) const fn new(instruments: I, view: V, elements: E, cells: C) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
        }
    }
}

impl<I: Instruments, V: FileViewServicePort, E: ElementReads, C: Cells> SyntaxRowsServicePort
    for SyntaxRowsService<I, V, E, C>
{
    fn comment_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl Instruments>,
    ) -> impl Iterator<Item = CommentRow> {
        let scope = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRowsService.comment_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let comment_kind = kind_bits(Kind::Token(Token::Comment));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &scope;
                if self.elements.kind_at(tree.elements, at) != comment_kind {
                    return None;
                }
                let span = ByteSpan {
                    start: self.elements.start_at(tree.elements, at),
                    end: self.elements.end_at(tree.elements, at),
                };
                let CommentBody { text: body, doc } =
                    comment(tree.source.row_text(span.start, span.end));
                let text = self.view.intern_derived(symbols, tree.source, body);
                Some(CommentRow {
                    id: self.cells.node_id(tree.file, at),
                    text: self.view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span,
                    doc,
                })
            })
    }

    fn syntax_error_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary<impl Instruments>,
    ) -> impl Iterator<Item = SyntaxErrorRow> {
        let scope = self.instruments.span(ryo_language::PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRowsService.syntax_error_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let root_kind = kind_bits(Kind::Node(Node::SourceFile));
        let roots = self
            .view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |at| {
                self.elements.kind_at(tree.elements, *at) == root_kind
                    && self.elements.parent_at(tree.elements, *at) == *at
            });
        roots
            .flat_map(move |_| self.elements.diagnostics(tree.elements).enumerate())
            .map(move |(index, diagnostic)| {
                let _span = &scope;
                let number = ChildOrdinal::from(u32::try_from(index).unwrap_or(u32::MAX));
                let phase =
                    self.view
                        .intern_derived(symbols, tree.source, NameText::from(PARSE_PHASE));
                let impact = self.view.intern_derived(
                    symbols,
                    tree.source,
                    NameText::from(INCOMPLETE_IMPACT),
                );
                let code = self.view.intern_derived(
                    symbols,
                    tree.source,
                    NameText::from(UNSPECIFIED_CODE),
                );
                let message = self
                    .view
                    .intern_derived(symbols, tree.source, diagnostic.message);
                SyntaxErrorRow {
                    id: self.cells.diagnostic_id(tree.file, number),
                    message: self.view.cell(message, symbols, tree.source, words),
                    phase: self.view.cell(phase, symbols, tree.source, words),
                    impact: self.view.cell(impact, symbols, tree.source, words),
                    code: self.view.cell(code, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: diagnostic.start,
                        end: diagnostic.end,
                    },
                }
            })
    }
}
