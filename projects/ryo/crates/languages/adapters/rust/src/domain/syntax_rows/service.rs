//! Derive borrowed Rust syntax rows while the caller consumes them.
use super::interface::SyntaxRowsServicePort;
use super::types::{CommentBody, SyntaxRowsPorts};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    BLOCK_CLOSE, BLOCK_OPEN, EMPTY_BLOCK, INCOMPLETE_IMPACT, INNER_BLOCK_DOC, INNER_LINE_DOC,
    LINE_OPEN, OUTER_BLOCK_DOC, OUTER_LINE_DOC, PARSE_PHASE, PLAIN_BLOCK_PREFIX, PLAIN_LINE_PREFIX,
    UNSPECIFIED_CODE,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::ChildOrdinal;
use ryo_language::CommentRow;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::SyntaxErrorRow;
use ryo_language::TableOrdinal;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

/// Strip delimiters and classify documentation with the same rustdoc exceptions.
fn comment(source: NameText<'_>) -> CommentBody<'_> {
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
    /// File traversal, syntax reads and row encoding selected by the worker.
    ports: SyntaxRowsPorts<V, E, C>,
}

impl<I: Instruments, V, E, C> SyntaxRowsService<I, V, E, C> {
    /// Bind the selected readers for this worker.
    pub(super) const fn new(instruments: I, ports: SyntaxRowsPorts<V, E, C>) -> Self {
        Self { instruments, ports }
    }
}

impl<I: Instruments, V: FileViewServicePort, E: ElementReads, C: Cells> SyntaxRowsServicePort
    for SyntaxRowsService<I, V, E, C>
{
    fn comment_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = CommentRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRowsService.comment_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let comment_kind = syntax_types::kind_bits(Kind::Token(Token::Comment));
        self.ports
            .view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &scope;
                if self.ports.elements.kind_at(tree.elements, at) != comment_kind {
                    return None;
                }
                let span = ByteSpan {
                    start: self.ports.elements.start_at(tree.elements, at),
                    end: self.ports.elements.end_at(tree.elements, at),
                };
                let CommentBody { text: body, doc } = comment(NameText::from(SymbolText::from((
                    tree.source,
                    span.start,
                    span.end,
                ))));
                let text = self.ports.view.intern_derived(symbols, tree.source, body);
                Some(CommentRow {
                    id: self.ports.cells.node_id(tree.file, at),
                    text: self.ports.view.cell(text, symbols, tree.source, words),
                    file: tree.file,
                    span,
                    doc,
                })
            })
    }

    fn syntax_error_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = SyntaxErrorRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxRowsService.syntax_error_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let root_kind = syntax_types::kind_bits(Kind::Node(Node::SourceFile));
        let roots = self
            .ports
            .view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter(move |at| {
                self.ports.elements.kind_at(tree.elements, *at) == root_kind
                    && self.ports.elements.parent_at(tree.elements, *at) == *at
            });
        roots
            .flat_map(move |_| self.ports.elements.diagnostics(tree.elements).enumerate())
            .map(move |(index, diagnostic)| {
                let _span = &scope;
                let number = ChildOrdinal::from(TableOrdinal::from_index(index).0);
                let phase = self.ports.view.intern_derived(
                    symbols,
                    tree.source,
                    NameText::from(PARSE_PHASE),
                );
                let impact = self.ports.view.intern_derived(
                    symbols,
                    tree.source,
                    NameText::from(INCOMPLETE_IMPACT),
                );
                let code = self.ports.view.intern_derived(
                    symbols,
                    tree.source,
                    NameText::from(UNSPECIFIED_CODE),
                );
                let message =
                    self.ports
                        .view
                        .intern_derived(symbols, tree.source, diagnostic.message);
                SyntaxErrorRow {
                    id: self.ports.cells.diagnostic_id(tree.file, number),
                    message: self.ports.view.cell(message, symbols, tree.source, words),
                    phase: self.ports.view.cell(phase, symbols, tree.source, words),
                    impact: self.ports.view.cell(impact, symbols, tree.source, words),
                    code: self.ports.view.cell(code, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: diagnostic.start,
                        end: diagnostic.end,
                    },
                }
            })
    }
}
