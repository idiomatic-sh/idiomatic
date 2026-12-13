//! The file tree writer adapter for `jsonc_parser`: writes the library's tokens and constructs
//! directly into `FileTreeWriter`, each node and token with its role under the construct open,
//! reusing the caller's open-construct stack across files.

use super::constants::{
    COMMENT_IN_JSON, CONTROL_IN_STRING, NO_VALUE, NOT_UTF8, TRAILING_COMMA_IN_JSON, UNREAD_TEXT,
};
use super::schemas::{piece_kind, token_piece};
use super::types::{DiagnosticCount, JsoncText, Piece, Reporting, TokenCursor};
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{DecodedString, Decodings, MemberNaming, OpenConstruct};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Dialect, Field, Kind, Valueness};
use crate::domain::syntax::{interface::Syntax, service::kind_bits};
use crate::domain::tokens::types::Token;
use jsonc_parser::ast::Value;
use jsonc_parser::common::Range;
use jsonc_parser::errors::ParseError;
use jsonc_parser::tokens::{Token as Scanned, TokenAndRange};
use jsonc_parser::{ParseResult, Scanner, ScannerOptions};
use ryo_language::{
    Count, FieldCode, FileTreeWriter, NameText, Offset, SyntaxAcceptance, TreeWrite as _,
};

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Where a range of the library starts.
fn start_of(range: Range) -> Offset {
    offset(Count::from(range.start))
}

/// Where a range of the library ends.
fn end_of(range: Range) -> Offset {
    offset(Count::from(range.end))
}

/// What the library scans: the same tokens the grammar reads.
const fn scanning() -> ScannerOptions {
    ScannerOptions {
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// Writes the parser result and diagnostics to one file tree.
pub(super) trait Sink {
    /// Finish the file with its tokens, constructs, and dialect-specific diagnostics.
    fn write(
        &mut self,
        outcome: &Result<ParseResult<'_>, ParseError>,
        whole: Count,
        dialect: Dialect,
    );
}

/// The tree written into the builder of a file's tree, and where its last token ends.
pub(super) struct JsonTokenWriter<'b, 'w, 't, 'd, 'o, I, V, G> {
    /// Records the parser's decoded strings.
    view: &'b V,
    /// Grammar selected by the provider.
    grammar: &'b G,
    /// What the tree is written through.
    builder: &'b mut FileTreeWriter<'w, I>,
    /// Where the last token written ends.
    end: Offset,
    /// The constructs open, the file first, borrowed from worker scratch to avoid per-file allocation.
    open: &'o mut Vec<OpenConstruct>,
    /// The text the library read.
    text: JsoncText<'t>,
    /// Whether text no token spans is told.
    reporting: Reporting,
    /// How many things have been said of the file.
    said: DiagnosticCount,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'d mut Decodings,
}

impl<'b, 'w, 't, 'd, 'o, I: ryo_language::Instruments, V: FileView, G: Syntax>
    JsonTokenWriter<'b, 'w, 't, 'd, 'o, I, V, G>
{
    /// Open the file node and bind the scratch buffers for this parse.
    pub(super) fn new(
        view: &'b V,
        grammar: &'b G,
        builder: &'b mut FileTreeWriter<'w, I>,
        decodings: &'d mut Decodings,
        open: &'o mut Vec<OpenConstruct>,
        text: JsoncText<'t>,
        reporting: Reporting,
    ) -> Self {
        builder.enter_node(
            kind_bits(piece_kind(Piece::File)),
            grammar.field_bits(Field::None),
            Offset::from(0_u32),
        );
        open.clear();
        open.push(OpenConstruct {
            kind: piece_kind(Piece::File),
            named: MemberNaming::Unnamed,
        });
        Self {
            view,
            grammar,
            builder,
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
                } else if self.grammar.is_value(kind) == Valueness::Value {
                    Field::Value
                } else {
                    Field::None
                }
            }
            Some(parent)
                if matches!(parent.kind, Kind::Node(Node::Array | Node::JsonText))
                    && self.grammar.is_value(kind) == Valueness::Value =>
            {
                Field::Value
            }
            Some(_) | None => Field::None,
        };
        self.grammar.field_bits(field)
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

    /// Writes the tokens that start before `before`, in the order of the file: the ones between the constructs.
    fn drain(&mut self, tokens: &[TokenAndRange<'_>], next: &mut TokenCursor, before: Offset) {
        while let Some(scanned) = tokens
            .get(next.0)
            .filter(|each| start_of(each.range) < before)
        {
            self.token(scanned);
            next.0 = next.0.saturating_add(1);
        }
    }

    /// Writes `value` of the library's tree: each object, member and array is opened where it starts
    /// and closed where it ends, and the tokens the library scanned are written between.
    fn walk(&mut self, value: &Value<'_>, tokens: &[TokenAndRange<'_>], next: &mut TokenCursor) {
        match value {
            Value::Object(object) => {
                self.drain(tokens, next, start_of(object.range));
                self.enter(Piece::Object, start_of(object.range));
                for property in &object.properties {
                    self.drain(tokens, next, start_of(property.range));
                    self.enter(Piece::Member, start_of(property.range));
                    self.walk(&property.value, tokens, next);
                    self.drain(tokens, next, end_of(property.range));
                    self.leave(end_of(property.range));
                }
                self.drain(tokens, next, end_of(object.range));
                self.leave(end_of(object.range));
            }
            Value::Array(array) => {
                self.drain(tokens, next, start_of(array.range));
                self.enter(Piece::Array, start_of(array.range));
                for element in &array.elements {
                    self.walk(element, tokens, next);
                }
                self.drain(tokens, next, end_of(array.range));
                self.leave(end_of(array.range));
            }
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_) => {}
        }
    }

    /// Writes the tokens of a file the library read, opening each construct where it starts and closing
    /// it where it ends.
    fn structured(&mut self, parsed: &ParseResult<'_>) {
        let tokens = parsed.tokens.as_deref().unwrap_or_default();
        let mut next = TokenCursor(0);
        if let Some(value) = &parsed.value {
            self.walk(value, tokens, &mut next);
        }
        self.drain(tokens, &mut next, Offset::from(u32::MAX));
    }

    /// Writes the tokens the library scans before it fails, flat under the root.
    fn flat(&mut self) {
        let mut scanner = Scanner::new(self.text.0, &scanning());
        while let Ok(Some(found)) = scanner.scan() {
            let piece = TokenAndRange {
                range: Range::new(scanner.token_start(), scanner.token_end()),
                token: found,
            };
            self.token(&piece);
        }
    }

    /// What a file read as json as the standard defines it has that json with comments has not, as
    /// diagnostics: a comment, a comma before a closing brace or bracket, and no value.
    fn strictness(&mut self, parsed: &ParseResult<'_>) {
        if parsed.value.is_none() {
            self.diagnose(
                NameText::from(NO_VALUE),
                Offset::from(0_u32),
                Offset::from(0_u32),
            );
        }
        let mut comma: Option<Range> = None;
        for scanned in parsed.tokens.iter().flatten() {
            match scanned.token {
                Scanned::CommentLine(_) | Scanned::CommentBlock(_) => {
                    self.diagnose(
                        NameText::from(COMMENT_IN_JSON),
                        start_of(scanned.range),
                        end_of(scanned.range),
                    );
                }
                Scanned::Comma => comma = Some(scanned.range),
                Scanned::CloseBrace | Scanned::CloseBracket => {
                    if let Some(trailing) = comma.take() {
                        self.diagnose(
                            NameText::from(TRAILING_COMMA_IN_JSON),
                            start_of(trailing),
                            end_of(trailing),
                        );
                    }
                }
                Scanned::OpenBrace
                | Scanned::OpenBracket
                | Scanned::Colon
                | Scanned::String(_)
                | Scanned::Word(_)
                | Scanned::Boolean(_)
                | Scanned::Number(_)
                | Scanned::Null => comma = None,
            }
        }
    }

    /// What a string of the file has that the standard does not allow and the library reads: a control
    /// character written as it is. Both dialects are told, as the configuration files of TypeScript and
    /// VS Code are.
    fn controls(&mut self, parsed: &ParseResult<'_>) {
        for scanned in parsed.tokens.iter().flatten() {
            if !matches!(scanned.token, Scanned::String(_)) {
                continue;
            }
            let inside = self
                .text
                .0
                .get(scanned.range.start..scanned.range.end)
                .unwrap_or_default();
            if let Some(found) = inside.bytes().position(|byte| byte < b' ') {
                let at = offset(Count::from(scanned.range.start + found));
                self.diagnose(
                    NameText::from(CONTROL_IN_STRING),
                    at,
                    offset(Count::from(scanned.range.start + found + 1)),
                );
            }
        }
    }

    /// What the library said of a file it could not read, as a diagnostic.
    fn refusal(&mut self, error: &ParseError) {
        let message = error.to_string();
        let range = error.range();
        self.diagnose(
            NameText::from(message.as_str()),
            start_of(range),
            end_of(range),
        );
    }

    /// Opens a compound construct (`Object`, `Member`, or `Array`) at `start`.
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

    /// Closes the current compound construct at `end`.
    fn leave(&mut self, end: Offset) {
        self.fill_to(end);
        self.builder.leave_node(end.max(self.end));
        let _: Option<OpenConstruct> = self.open.pop();
    }

    /// Writes a scanned token and records decoded string text when applicable.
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

    /// Fills any trailing gap up to `length` and closes the root file node.
    fn close(&mut self, length: Offset) {
        self.fill_to(length);
        self.builder.leave_node(length);
    }

    /// Records a syntax diagnostic spanning `start..end`.
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
        self.said.0 = self.said.0.saturating_add(1);
    }
}

impl<I: ryo_language::Instruments, V: FileView, G: Syntax> Sink
    for JsonTokenWriter<'_, '_, '_, '_, '_, I, V, G>
{
    fn write(
        &mut self,
        outcome: &Result<ParseResult<'_>, ParseError>,
        whole: Count,
        dialect: Dialect,
    ) {
        let length = offset(whole);
        match outcome {
            Ok(parsed) => self.structured(parsed),
            Err(_) => self.flat(),
        }
        self.close(length);
        if self.text.0.len() < usize::from(whole) {
            self.diagnose(
                NameText::from(NOT_UTF8),
                offset(Count::from(self.text.0.len())),
                length,
            );
        }
        match outcome {
            Ok(parsed) => {
                self.controls(parsed);
                if dialect == Dialect::Strict {
                    self.strictness(parsed);
                }
            }
            Err(error) => self.refusal(error),
        }
        self.builder.set_syntax_acceptance(if self.said.0 == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
    }
}
