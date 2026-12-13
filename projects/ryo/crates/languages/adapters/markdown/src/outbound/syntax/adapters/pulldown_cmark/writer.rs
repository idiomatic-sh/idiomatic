//! Lossless `FileTreeWriter` driver for `pulldown_cmark`: emits nodes, tokens, and gap tokens
//! (whitespace, markup, and link-reference definitions) with parent-child field roles while
//! reusing per-worker buffers across files.

use super::constants::WHITE_SPACE;
use super::types::Passed;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::RecordDecoded;
use crate::domain::file_view::types::{Decodings, PendingCarry, WalkBuffers};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::syntax::{interface::Syntax, service::kind_bits};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, FieldCode, FileTreeWriter, NameText, Offset, TreeWrite as _};

/// Writes a lossless Markdown syntax tree into `FileTreeWriter` using reused scratch buffers.
pub(super) struct NumberedWriter<'b, 'w, 'd, 's, I, R, G> {
    /// Records token text for the relation readers.
    decoded: &'d R,
    /// Field rules shared by all writers of this provider.
    grammar: &'d G,
    /// Target file tree writer.
    pub(super) builder: &'b mut FileTreeWriter<'w, I>,
    /// Source file bytes for gap whitespace/markup classification.
    source: ByteSlice<'s>,
    /// Reused decoded token text store.
    decodings: &'d mut Decodings,
    /// Reused event-walk and gap-tokenizer buffers.
    pub(super) walk: &'d mut WalkBuffers,
    /// Index of the next link-reference definition not yet passed.
    passed: Passed,
    /// Byte offset where the last emitted token ended.
    end: Offset,
}

/// Binds the recorder once, lending it to each file's writer.
#[derive(Debug)]
pub(super) struct NumberedWriters<R, G> {
    /// Token text recorder chosen at provider composition.
    decoded: R,
    /// The same grammar assigns the root code and all descendant codes.
    pub(super) grammar: G,
}

impl<R: RecordDecoded, G: Syntax> NumberedWriters<R, G> {
    /// Select the recorder for all files.
    pub(super) const fn new(decoded: R, grammar: G) -> Self {
        Self { decoded, grammar }
    }

    /// Opens a numbered writer whose document root node is already entered on `builder`.
    pub(super) fn open<'b, 'w, 'd, 's, I>(
        &'d self,
        builder: &'b mut FileTreeWriter<'w, I>,
        source: ByteSlice<'s>,
        decodings: &'d mut Decodings,
        walk: &'d mut WalkBuffers,
    ) -> NumberedWriter<'b, 'w, 'd, 's, I, R, G>
    where
        I: ryo_language::Instruments,
    {
        walk.numbered_open.clear();
        walk.numbered_open.push(Kind::Node(Node::Root));
        NumberedWriter {
            builder,
            decoded: &self.decoded,
            grammar: &self.grammar,
            source,
            decodings,
            walk,
            passed: Passed(0),
            end: Offset::from(0_u32),
        }
    }
}

impl<I: ryo_language::Instruments, R: RecordDecoded, G: Syntax>
    NumberedWriter<'_, '_, '_, '_, I, R, G>
{
    /// Computes the field code for `kind` under the currently open parent node.
    fn field(&self, kind: Kind) -> FieldCode {
        let role = self
            .walk
            .numbered_open
            .last()
            .map_or(Field::None, |parent| {
                self.grammar.field_between(*parent, kind)
            });
        self.grammar.field_bits(role)
    }

    /// Emits a plain token of `kind` over `from..to`.
    fn emit_token(&mut self, kind: Kind, from: Offset, to: Offset) {
        let field = self.field(kind);
        self.builder.token(kind_bits(kind), field, from, to);
    }

    /// Emits a token of `kind` over `from..to` and records its decoded text.
    fn emit_decoded(&mut self, kind: Kind, from: Offset, to: Offset, text: NameText<'_>) {
        let field = self.field(kind);
        self.builder.token(kind_bits(kind), field, from, to);
        self.decoded.record(self.decodings, from, to, text);
    }

    /// Emits a plain gap slice as whitespace or markup (attaching any pending carried text to the
    /// first non-whitespace markup token).
    fn emit_plain(&mut self, from: Offset, to: Offset) {
        let source: &[u8] = self.source.into();
        let bytes = source
            .get(
                usize::try_from(u32::from(from)).unwrap_or(usize::MAX)
                    ..usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
            )
            .unwrap_or_default();
        if bytes.iter().all(|byte| WHITE_SPACE.contains(byte)) {
            self.emit_token(Kind::Token(Token::Whitespace), from, to);
        } else if self.walk.pending_state == PendingCarry::Carrying {
            self.walk.pending_state = PendingCarry::Empty;
            let field = self.field(Kind::Extra(Extra::Markup));
            self.builder
                .token(kind_bits(Kind::Extra(Extra::Markup)), field, from, to);
            self.decoded.record(
                self.decodings,
                from,
                to,
                NameText::from(self.walk.pending_text.0.as_str()),
            );
        } else {
            self.emit_token(Kind::Extra(Extra::Markup), from, to);
        }
    }

    /// Writes the gap bytes from `from` to `to`, interleaving any link-reference definitions.
    fn fill_gap(&mut self, from: Offset, to: Offset) {
        let mut cursor = from;
        while cursor < to {
            while self
                .walk
                .definitions
                .get(self.passed.0)
                .is_some_and(|record| record.end <= cursor)
            {
                self.passed.0 += 1;
            }
            let next = self.walk.definitions.get(self.passed.0).copied();
            if let Some(record) = next.filter(|record| record.start <= cursor) {
                let stop = record.end.min(to);
                let field = self.field(Kind::Node(Node::Definition));
                self.builder
                    .token(kind_bits(Kind::Node(Node::Definition)), field, cursor, stop);
                let label = self
                    .walk
                    .definition_labels
                    .0
                    .get(usize::from(record.label.start)..usize::from(record.label.end))
                    .unwrap_or_default();
                self.decoded
                    .record(self.decodings, cursor, stop, NameText::from(label));
                cursor = stop;
            } else if let Some(start) = next.map(|record| record.start).filter(|&start| start < to)
            {
                self.emit_plain(cursor, start);
                cursor = start;
            } else {
                self.emit_plain(cursor, to);
                cursor = to;
            }
        }
    }

    /// Fills any uncovered gap bytes up to `to`.
    pub(super) fn fill_to(&mut self, to: Offset) {
        if to > self.end {
            let from = self.end;
            self.fill_gap(from, to);
            self.end = to;
        }
    }

    /// Opens a node of `kind` at `start` after filling any preceding gap.
    pub(super) fn enter(&mut self, kind: Kind, start: Offset) {
        self.fill_to(start);
        let field = self.field(kind);
        self.builder
            .enter_node(kind_bits(kind), field, start.max(self.end));
        self.walk.numbered_open.push(kind);
    }

    /// Closes the innermost open node at the end of the last emitted token.
    pub(super) fn leave(&mut self) {
        self.builder.leave_node(self.end);
        let _: Option<Kind> = self.walk.numbered_open.pop();
    }

    /// Emits a token of `kind` over `start..end` after filling any preceding gap.
    pub(super) fn token(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.fill_to(start);
        let clamped_start = start.max(self.end);
        let clamped_end = end.max(clamped_start);
        self.emit_token(kind, clamped_start, clamped_end);
        self.end = clamped_end;
    }

    /// Emits a decoded token of `kind` over `start..end` after filling any preceding gap.
    pub(super) fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: NameText<'_>) {
        self.fill_to(start);
        let clamped_start = start.max(self.end);
        let clamped_end = end.max(clamped_start);
        self.emit_decoded(kind, clamped_start, clamped_end, text);
        self.end = clamped_end;
    }

    /// Clears any pending carried text on construct exit.
    pub(super) fn clear_pending(&mut self) {
        self.walk.pending_state = PendingCarry::Empty;
    }

    /// Sets the pending carried text to be attached to the next non-whitespace markup token.
    pub(super) fn set_pending(&mut self, text: NameText<'_>) {
        self.walk.pending_text.0.clear();
        self.walk.pending_text.0.push_str(<&str>::from(text));
        self.walk.pending_state = PendingCarry::Carrying;
    }

    /// Finishes the document: fills the gap up to `read`, emits any invalid UTF-8 tail up to
    /// `length` as `Extra::Error`, and closes the document root node.
    pub(super) fn finish(&mut self, read: Offset, length: Offset) {
        self.fill_to(read);
        if length > self.end {
            let from = self.end;
            self.emit_token(Kind::Extra(Extra::Error), from, length);
            self.end = length;
        }
        self.builder.leave_node(length);
    }
}
