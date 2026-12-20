//! The syntax port, implemented with `jsonc_parser`, the parser of dprint, Deno and swc for JSON
//! and JSON with comments: its tokens and the objects, members and arrays of its tree are written
//! straight into the file tree writer. The library reads the grammar of json with comments, which
//! every dialect shares, so the tree of a file is the same whichever dialect the file is read as;
//! the dialect decides only what the file is told: a file read as json as the standard defines it
//! gets a diagnostic for each comment and each trailing comma, and one for a file with no value. A
//! file the library cannot read is a flat tree of the tokens the library scans before it fails,
//! then the text it could not read, with the library's one diagnostic. The tree is lossless: white
//! space the library skips is written as `ws` tokens, and text no token spans as text it could not
//! read.
//!
//! The library's names stop in the schemas; what leaves is the language's own `Kind`.
use super::constants::{
    COMMENT_IN_JSON, CONTROL_IN_STRING, NO_VALUE, NOT_UTF8, TRAILING_COMMA_IN_JSON, UNREAD_TEXT,
};
use super::schemas;
use super::types::{DiagnosticCount, JsoncText, Piece, Reporting, TokenCursor, WriteCursor};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedString, MemberNaming, OpenConstruct, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Dialect, Field, Kind, Valueness};
use crate::domain::tokens::types::Token;
use ryo_language::TableOrdinal;

use jsonc_parser::ast::Value;
use jsonc_parser::common::Range;
use jsonc_parser::errors::ParseError;
use jsonc_parser::tokens::{Token as Scanned, TokenAndRange};
use jsonc_parser::{
    CollectOptions, CommentCollectionStrategy, ParseOptions, ParseResult, Scanner, ScannerOptions,
};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// The `jsonc_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxJsoncParserAdapter<I, T, V> {
    /// Reads the valid UTF-8 prefix of the source.
    source: T,
    /// Records decoded token spellings.
    view: V,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
}

impl<I, T, V> SyntaxJsoncParserAdapter<I, T, V> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, source: T, view: V) -> Self {
        Self {
            source,
            view,
            instruments,
        }
    }
}

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(TableOrdinal::from_index(usize::from(index)).0)
}

/// Where a range of the library starts.
fn start_of(range: Range) -> Offset {
    offset(Count::from(range.start))
}

/// Where a range of the library ends.
fn end_of(range: Range) -> Offset {
    offset(Count::from(range.end))
}

/// What the library reads: the grammar of json with comments, and nothing the library adds beyond it.
const fn grammar() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_loose_object_property_names: false,
        allow_trailing_commas: true,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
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

impl<I: Instruments, T: Trees + Send + Sync + 'static, V: FileViewServicePort<Instruments = I>>
    SyntaxReadServicePort<I> for SyntaxJsoncParserAdapter<I, T, V>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxJsoncParserReader<'a, Tree, I, T, V>;
}

/// The worker and output writer for this visit.
pub(super) struct SyntaxJsoncParserReader<'a, Tree, I, T, V> {
    /// Shared parser configuration.
    parser: &'a SyntaxJsoncParserAdapter<I, T, V>,
    /// Engine destination for this visit.
    builder: &'a mut Tree,
    /// Only the parser owns these buffers during this visit.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree, I, T, V>
    From<(
        &'a SyntaxJsoncParserAdapter<I, T, V>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxJsoncParserReader<'a, Tree, I, T, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxJsoncParserAdapter<I, T, V>,
            &'a mut Tree,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    T: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> BoundSyntaxServicePort for SyntaxJsoncParserReader<'_, Tree, I, T, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        self.scratch.decodings.places.clear();
        self.scratch.decodings.text.0.clear();
        let dialect = Dialect::from(request.path);
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxJsoncParserAdapter.read)
        )));
        let readable = self.parser.source.readable_text(request.source);
        let content = JsoncText(<&str>::from(readable.0));
        self.builder.enter_node(
            KindBits::from(schemas::piece_kind(Piece::File)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        let outcome = parsed(content);
        self.scratch.open.clear();
        self.scratch.open.push(OpenConstruct {
            kind: schemas::piece_kind(Piece::File),
            named: MemberNaming::Unnamed,
        });
        let mut cursor = WriteCursor {
            end: Offset::from(0_u32),
            reporting: reporting_of(&outcome),
            said: DiagnosticCount(0),
        };
        self.write(
            &mut cursor,
            &outcome,
            content,
            Count::from(<&[u8]>::from(request.source).len()),
            dialect,
        );
        self.builder.set_syntax_acceptance(if cursor.said.0 == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}

/// What the library makes of `content`.
fn parsed(content: JsoncText<'_>) -> Result<ParseResult<'_>, ParseError> {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::AsTokens,
        tokens: true,
    };
    jsonc_parser::parse_to_ast(content.0, &collect, &grammar())
}

/// Whether text no token spans is told: when the library read the file it said nothing of it, and
/// when it did not, it said what it could.
const fn reporting_of(outcome: &Result<ParseResult<'_>, ParseError>) -> Reporting {
    if outcome.is_ok() {
        Reporting::Told
    } else {
        Reporting::Silent
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    T: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> SyntaxJsoncParserReader<'_, Tree, I, T, V>
{
    /// The role `kind` has under the construct open: a member's first string is its name and its
    /// other value its value; each value of an array and the value of the file is a value.
    fn field(&mut self, kind: Kind) -> FieldCode {
        let field = match self.scratch.open.last_mut() {
            Some(parent) if parent.kind == Kind::Node(Node::Member) => {
                if kind == Kind::Token(Token::String) && parent.named == MemberNaming::Unnamed {
                    parent.named = MemberNaming::Named;
                    Field::Name
                } else if Valueness::from(kind) == Valueness::Value {
                    Field::Value
                } else {
                    Field::None
                }
            }
            Some(parent)
                if matches!(parent.kind, Kind::Node(Node::Array | Node::JsonText))
                    && Valueness::from(kind) == Valueness::Value =>
            {
                Field::Value
            }
            Some(_) | None => Field::None,
        };
        FieldCode::from(field)
    }

    /// Writes the bytes between two tokens: white space, then, if anything is left, text the parser
    /// could not read.
    fn fill_to(&mut self, cursor: &mut WriteCursor, text: JsoncText<'_>, to: Offset) {
        if to <= cursor.end {
            return;
        }
        let from = cursor.end;
        let start = usize::try_from(u32::from(from)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(to)).unwrap_or(usize::MAX);
        let blanks = text.0.get(start..end).map_or(0, |gap| {
            gap.len() - gap.trim_start_matches([' ', '\t', '\n', '\r']).len()
        });
        let middle = Offset::from(TableOrdinal::from_index(start.saturating_add(blanks)).0);
        if blanks > 0 {
            let kind = schemas::piece_kind(Piece::Whitespace);
            let field = self.field(kind);
            self.builder
                .token(KindBits::from(kind), field, from, middle);
        }
        if middle < to {
            let kind = schemas::piece_kind(Piece::Unread);
            let field = self.field(kind);
            self.builder.token(KindBits::from(kind), field, middle, to);
            if cursor.reporting == Reporting::Told && text.0.get(start..end).is_some() {
                self.diagnose(cursor, NameText::from(UNREAD_TEXT), middle, to);
            }
        }
        cursor.end = to;
    }

    /// Opens a compound construct (`Object`, `Member`, or `Array`) at `start`.
    fn enter(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        piece: Piece,
        start: Offset,
    ) {
        self.fill_to(cursor, text, start);
        let kind = schemas::piece_kind(piece);
        let field = self.field(kind);
        self.builder
            .enter_node(KindBits::from(kind), field, start.max(cursor.end));
        self.scratch.open.push(OpenConstruct {
            kind,
            named: MemberNaming::Unnamed,
        });
    }

    /// Closes the current compound construct at `end`.
    fn leave(&mut self, cursor: &mut WriteCursor, text: JsoncText<'_>, end: Offset) {
        self.fill_to(cursor, text, end);
        self.builder.leave_node(end.max(cursor.end));
        let _: Option<OpenConstruct> = self.scratch.open.pop();
    }

    /// Writes a scanned token and records decoded string text when applicable.
    fn token(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        scanned: &TokenAndRange<'_>,
    ) {
        let kind = schemas::piece_kind(schemas::token_piece(&scanned.token));
        let start = Offset::from(TableOrdinal::from_index(scanned.range.start).0);
        let end = Offset::from(TableOrdinal::from_index(scanned.range.end).0);
        self.fill_to(cursor, text, start);
        let start = start.max(cursor.end);
        let end = end.max(start);
        let field = self.field(kind);
        match &scanned.token {
            Scanned::String(decoded) => {
                self.builder.token(KindBits::from(kind), field, start, end);
                self.parser.view.record(
                    &mut self.scratch.decodings,
                    start,
                    end,
                    DecodedString(decoded),
                );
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
                self.builder.token(KindBits::from(kind), field, start, end);
            }
        }
        cursor.end = end;
    }

    /// Fills any trailing gap up to `length` and closes the root file node.
    fn close(&mut self, cursor: &mut WriteCursor, text: JsoncText<'_>, length: Offset) {
        self.fill_to(cursor, text, length);
        self.builder.leave_node(length);
        let _: Option<OpenConstruct> = self.scratch.open.pop();
    }

    /// Records a syntax diagnostic spanning `start..end`.
    fn diagnose(
        &mut self,
        cursor: &mut WriteCursor,
        message: NameText<'_>,
        start: Offset,
        end: Offset,
    ) {
        self.builder.diagnose(start, end, message);
        cursor.said.0 = cursor.said.0.saturating_add(1);
    }

    /// Writes the tokens that start before `before`, in the order of the file: the ones between the constructs.
    fn drain(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        tokens: &[TokenAndRange<'_>],
        next: &mut TokenCursor,
        before: Offset,
    ) {
        while let Some(scanned) = tokens
            .get(next.0)
            .filter(|each| start_of(each.range) < before)
        {
            self.token(cursor, text, scanned);
            next.0 = next.0.saturating_add(1);
        }
    }

    /// Writes `value` of the library's tree: each object, member and array is opened where it starts
    /// and closed where it ends, and the tokens the library scanned are written between.
    fn walk(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        value: &Value<'_>,
        tokens: &[TokenAndRange<'_>],
        next: &mut TokenCursor,
    ) {
        match value {
            Value::Object(object) => {
                self.drain(cursor, text, tokens, next, start_of(object.range));
                self.enter(cursor, text, Piece::Object, start_of(object.range));
                for property in &object.properties {
                    self.drain(cursor, text, tokens, next, start_of(property.range));
                    self.enter(cursor, text, Piece::Member, start_of(property.range));
                    self.walk(cursor, text, &property.value, tokens, next);
                    self.drain(cursor, text, tokens, next, end_of(property.range));
                    self.leave(cursor, text, end_of(property.range));
                }
                self.drain(cursor, text, tokens, next, end_of(object.range));
                self.leave(cursor, text, end_of(object.range));
            }
            Value::Array(array) => {
                self.drain(cursor, text, tokens, next, start_of(array.range));
                self.enter(cursor, text, Piece::Array, start_of(array.range));
                for element in &array.elements {
                    self.walk(cursor, text, element, tokens, next);
                }
                self.drain(cursor, text, tokens, next, end_of(array.range));
                self.leave(cursor, text, end_of(array.range));
            }
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_) => {}
        }
    }

    /// Writes the tokens of a file the library read, opening each construct where it starts and closing
    /// it where it ends.
    fn structured(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        parsed: &ParseResult<'_>,
    ) {
        let tokens = parsed.tokens.as_deref().unwrap_or_default();
        let mut next = TokenCursor(0);
        if let Some(value) = &parsed.value {
            self.walk(cursor, text, value, tokens, &mut next);
        }
        self.drain(cursor, text, tokens, &mut next, Offset::from(u32::MAX));
    }

    /// Writes the tokens the library scans before it fails, flat under the root.
    fn flat(&mut self, cursor: &mut WriteCursor, text: JsoncText<'_>) {
        let mut scanner = Scanner::new(text.0, &scanning());
        while let Ok(Some(found)) = scanner.scan() {
            let piece = TokenAndRange {
                range: Range::new(scanner.token_start(), scanner.token_end()),
                token: found,
            };
            self.token(cursor, text, &piece);
        }
    }

    /// What a file read as json as the standard defines it has that json with comments has not, as
    /// diagnostics: a comment, a comma before a closing brace or bracket, and no value.
    fn strictness(&mut self, cursor: &mut WriteCursor, parsed: &ParseResult<'_>) {
        if parsed.value.is_none() {
            self.diagnose(
                cursor,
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
                        cursor,
                        NameText::from(COMMENT_IN_JSON),
                        start_of(scanned.range),
                        end_of(scanned.range),
                    );
                }
                Scanned::Comma => comma = Some(scanned.range),
                Scanned::CloseBrace | Scanned::CloseBracket => {
                    if let Some(trailing) = comma.take() {
                        self.diagnose(
                            cursor,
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
    fn controls(
        &mut self,
        cursor: &mut WriteCursor,
        parsed: &ParseResult<'_>,
        text: JsoncText<'_>,
    ) {
        for scanned in parsed.tokens.iter().flatten() {
            if !matches!(scanned.token, Scanned::String(_)) {
                continue;
            }
            let inside = text
                .0
                .get(scanned.range.start..scanned.range.end)
                .unwrap_or_default();
            if let Some(found) = inside.bytes().position(|byte| byte < b' ') {
                let at = offset(Count::from(scanned.range.start + found));
                self.diagnose(
                    cursor,
                    NameText::from(CONTROL_IN_STRING),
                    at,
                    offset(Count::from(scanned.range.start + found + 1)),
                );
            }
        }
    }

    /// What the library said of a file it could not read, as a diagnostic.
    fn refusal(&mut self, cursor: &mut WriteCursor, error: &ParseError) {
        let message = error.to_string();
        let range = error.range();
        self.diagnose(
            cursor,
            NameText::from(message.as_str()),
            start_of(range),
            end_of(range),
        );
    }

    /// Writes what the library read of a file under the open file node, followed by its diagnostics.
    fn write(
        &mut self,
        cursor: &mut WriteCursor,
        outcome: &Result<ParseResult<'_>, ParseError>,
        content: JsoncText<'_>,
        whole: Count,
        dialect: Dialect,
    ) {
        let length = offset(whole);
        match outcome {
            Ok(parsed) => self.structured(cursor, content, parsed),
            Err(_) => self.flat(cursor, content),
        }
        self.close(cursor, content, length);
        if content.0.len() < usize::from(whole) {
            self.diagnose(
                cursor,
                NameText::from(NOT_UTF8),
                offset(Count::from(content.0.len())),
                length,
            );
        }
        match outcome {
            Ok(parsed) => {
                self.controls(cursor, parsed, content);
                if dialect == Dialect::Strict {
                    self.strictness(cursor, parsed);
                }
            }
            Err(error) => self.refusal(cursor, error),
        }
    }
}
