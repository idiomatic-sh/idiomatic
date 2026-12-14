//! The file tree writer adapter for `jsonc_parser`: writes the library's tokens and constructs
//! directly into `FileTreeWriter`, each node and token with its role under the construct open,
//! reusing the caller's open-construct stack across files.

use super::constants::UNREAD_TEXT;
use super::schemas::{piece_kind, token_piece};
use super::types::{DiagnosticCount, JsoncText, Piece, Reporting};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedString, Decodings, MemberNaming, OpenConstruct};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, is_value, kind_bits};
use crate::domain::syntax::types::{Field, Kind, Valueness};
use crate::domain::tokens::types::Token;
use jsonc_parser::tokens::{Token as Scanned, TokenAndRange};
use ryo_language::{FieldCode, FileTreeWriter, NameText, Offset, TreeWrite as _};

/// What the `jsonc_parser` traversal writes into: constructs entered and left, tokens written,
/// the root closed, and diagnostics recorded.
pub(super) trait Sink {
    /// Opens a compound construct (`Object`, `Member`, or `Array`) at `start`.
    fn enter(&mut self, piece: Piece, start: Offset);
    /// Closes the current compound construct at `end`.
    fn leave(&mut self, end: Offset);
    /// Writes a scanned token and records decoded string text when applicable.
    fn token(&mut self, scanned: &TokenAndRange<'_>);
    /// Fills any trailing gap up to `length` and closes the root file node.
    fn close(&mut self, length: Offset);
    /// Records a syntax diagnostic spanning `start..end`.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset);
}

/// The tree written into the builder of a file's tree, and where its last token ends.
pub(super) struct Numbered<'b, 'w, 't, 'd, 'o, I, V> {
    /// Records decoded tokens for this walk.
    view: &'b V,
    /// What the tree is written through.
    pub(super) builder: &'b mut FileTreeWriter<'w, I>,
    /// Where the last token written ends.
    pub(super) end: Offset,
    /// The constructs open, the file first, borrowed from worker scratch to avoid per-file allocation.
    open: &'o mut Vec<OpenConstruct>,
    /// The text the library read.
    text: JsoncText<'t>,
    /// Whether text no token spans is told.
    reporting: Reporting,
    /// How many things have been said of the file.
    pub(super) said: DiagnosticCount,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'d mut Decodings,
}

impl<'b, 'w, 't, 'd, 'o, I: ryo_language::Instruments, V: FileViewServicePort<I>>
    Numbered<'b, 'w, 't, 'd, 'o, I, V>
{
    /// A tree written through `builder`, whose file node is open.
    pub(super) fn new(
        view: &'b V,
        builder: &'b mut FileTreeWriter<'w, I>,
        decodings: &'d mut Decodings,
        open: &'o mut Vec<OpenConstruct>,
        text: JsoncText<'t>,
        reporting: Reporting,
    ) -> Self {
        open.clear();
        open.push(OpenConstruct {
            kind: piece_kind(Piece::File),
            named: MemberNaming::Unnamed,
        });
        Self {
            builder,
            view,
            end: Offset::from(0_u32),
            open,
            text,
            reporting,
            said: DiagnosticCount(0),
            decodings,
        }
    }

    /// The role `kind` has under the construct open: a member's first string is its name and its
    /// other value its value; each value of an array and the value of the file is a value.
    fn field(&mut self, kind: Kind) -> FieldCode {
        let field = match self.open.last_mut() {
            Some(parent) if parent.kind == Kind::Node(Node::Member) => {
                if kind == Kind::Token(Token::String) && parent.named == MemberNaming::Unnamed {
                    parent.named = MemberNaming::Named;
                    Field::Name
                } else if is_value(kind) == Valueness::Value {
                    Field::Value
                } else {
                    Field::None
                }
            }
            Some(parent)
                if matches!(parent.kind, Kind::Node(Node::Array | Node::JsonText))
                    && is_value(kind) == Valueness::Value =>
            {
                Field::Value
            }
            Some(_) | None => Field::None,
        };
        field_bits(field)
    }

    /// Writes the bytes between two tokens: white space, then, if anything is left, text the parser
    /// could not read.
    fn fill_to(&mut self, to: Offset) {
        if to <= self.end {
            return;
        }
        let from = self.end;
        let start = usize::try_from(u32::from(from)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(to)).unwrap_or(usize::MAX);
        let blanks = self.text.0.get(start..end).map_or(0, |gap| {
            gap.len() - gap.trim_start_matches([' ', '\t', '\n', '\r']).len()
        });
        let middle = Offset::from(u32::try_from(start.saturating_add(blanks)).unwrap_or(u32::MAX));
        if blanks > 0 {
            let kind = piece_kind(Piece::Whitespace);
            let field = self.field(kind);
            self.builder.token(kind_bits(kind), field, from, middle);
        }
        if middle < to {
            let kind = piece_kind(Piece::Unread);
            let field = self.field(kind);
            self.builder.token(kind_bits(kind), field, middle, to);
            if self.reporting == Reporting::Told && self.text.0.get(start..end).is_some() {
                self.diagnose(NameText::from(UNREAD_TEXT), middle, to);
            }
        }
        self.end = to;
    }
}

impl<I: ryo_language::Instruments, V: FileViewServicePort<I>> Sink
    for Numbered<'_, '_, '_, '_, '_, I, V>
{
    fn enter(&mut self, piece: Piece, start: Offset) {
        self.fill_to(start);
        let kind = piece_kind(piece);
        let field = self.field(kind);
        self.builder
            .enter_node(kind_bits(kind), field, start.max(self.end));
        self.open.push(OpenConstruct {
            kind,
            named: MemberNaming::Unnamed,
        });
    }

    fn leave(&mut self, end: Offset) {
        self.fill_to(end);
        self.builder.leave_node(end.max(self.end));
        let _: Option<OpenConstruct> = self.open.pop();
    }

    fn token(&mut self, scanned: &TokenAndRange<'_>) {
        let kind = piece_kind(token_piece(&scanned.token));
        let start = Offset::from(u32::try_from(scanned.range.start).unwrap_or(u32::MAX));
        let end = Offset::from(u32::try_from(scanned.range.end).unwrap_or(u32::MAX));
        self.fill_to(start);
        let start = start.max(self.end);
        let end = end.max(start);
        let field = self.field(kind);
        match &scanned.token {
            Scanned::String(decoded) => {
                self.builder.token(kind_bits(kind), field, start, end);
                self.view
                    .record(self.decodings, start, end, DecodedString(decoded));
            }
            Scanned::OpenBrace
            | Scanned::CloseBrace
            | Scanned::OpenBracket
            | Scanned::CloseBracket
            | Scanned::Comma
            | Scanned::Colon
            | Scanned::Word(_)
            | Scanned::Boolean(_)
            | Scanned::Number(_)
            | Scanned::Null
            | Scanned::CommentLine(_)
            | Scanned::CommentBlock(_) => {
                self.builder.token(kind_bits(kind), field, start, end);
            }
        }
        self.end = end;
    }

    fn close(&mut self, length: Offset) {
        self.fill_to(length);
        self.builder.leave_node(length);
    }

    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
        self.said.0 = self.said.0.saturating_add(1);
    }
}
