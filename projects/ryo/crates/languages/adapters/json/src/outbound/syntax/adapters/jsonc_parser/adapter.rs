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
use super::types::{Container, DiagnosticCount, JsoncText, Piece, WriteCursor};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedString, ParserScratch, TokenRun};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Dialect, Field, Kind, Valueness};
use crate::domain::tokens::types::Token;

use jsonc_parser::ast::Value;
use jsonc_parser::common::Range;
use jsonc_parser::errors::ParseError;
use jsonc_parser::tokens::{Token as Scanned, TokenAndRange};
use jsonc_parser::{
    CollectOptions, CommentCollectionStrategy, ParseOptions, ParseResult, Scanner, ScannerOptions,
};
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
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, Position, TokenDemand, TokenProjection, TokenText,
};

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
        let demand = self.builder.token_demand();
        let readable = self.parser.source.readable_text(request.source);
        let content = JsoncText(<&str>::from(readable.0));
        self.builder.defer_tokens();
        self.builder.enter_node(
            KindBits::from(schemas::piece_kind(Piece::File)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        let mut outcome = parsed(content);
        self.scratch.runs.clear();
        let mut cursor = WriteCursor {
            parent: Container {
                id: Position::from(0_u32),
                kind: Kind::Node(Node::JsonText),
                next: ChildOrdinal::from(0),
            },
            scanned: Count::from(0_usize),
            end: Offset::from(0_u32),
            said: DiagnosticCount(0),
        };
        self.write(
            &mut cursor,
            &mut outcome,
            content,
            Count::from(<&[u8]>::from(request.source).len()),
            dialect,
            demand,
        );
        self.builder.set_syntax_acceptance(if cursor.said.0 == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.scratch.runs.clear();
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}

/// What the library makes of `content`.
fn parsed(content: JsoncText<'_>) -> Result<ParseResult<'_>, ParseError> {
    // The native stream is also the source of control character, comment and
    // trailing comma diagnostics. Those reports are independent of projection.
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::AsTokens,
        tokens: true,
    };
    jsonc_parser::parse_to_ast(content.0, &collect, &grammar())
}

impl<
    Tree: TreeRead,
    I: Instruments,
    T: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> SyntaxJsoncParserReader<'_, Tree, I, T, V>
{
    /// A compound child is always a value except for the members of an object.
    fn enter(&mut self, cursor: &mut WriteCursor, piece: Piece, start: Offset) -> Container {
        let kind = schemas::piece_kind(piece);
        let id = Position::from(u32::try_from(self.builder.kind_codes().len()).unwrap_or(u32::MAX));
        let field = if piece == Piece::Member {
            Field::None
        } else {
            Field::Value
        };
        self.builder.enter_node(
            KindBits::from(kind),
            FieldCode::from(field),
            start.max(cursor.end),
        );
        let mut previous = cursor.parent;
        previous.next = ChildOrdinal::from(u32::from(previous.next).saturating_add(1));
        cursor.parent = Container {
            id,
            kind,
            next: ChildOrdinal::from(0),
        };
        previous
    }

    /// Restore the outer sibling cursor after a compound child.
    fn leave(&mut self, cursor: &mut WriteCursor, previous: Container) {
        self.builder.leave_node(cursor.end);
        cursor.parent = previous;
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

    /// Count the native leaves and gaps below one parent. Keep only the attachment
    /// boundary, so the scanner's own tokens remain the sole lexical storage.
    fn drain(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        tokens: &[TokenAndRange<'_>],
        before: Offset,
    ) {
        let mut count = 0_usize;
        while let Some(scanned) = tokens
            .get(usize::from(cursor.scanned))
            .filter(|each| start_of(each.range) < before)
        {
            count += usize::from(self.gap(cursor, text, start_of(scanned.range))) + 1;
            cursor.end = cursor.end.max(end_of(scanned.range));
            cursor.scanned = Count::from(usize::from(cursor.scanned) + 1);
        }
        count += usize::from(self.gap(cursor, text, before));
        if count != 0 && self.builder.token_demand() == TokenDemand::WithTokens {
            let parent = &mut cursor.parent;
            self.scratch.runs.push(TokenRun {
                parent: parent.id,
                kind: parent.kind,
                first: parent.next,
                count: Count::from(count),
            });
            parent.next = ChildOrdinal::from(
                u32::from(parent.next).saturating_add(u32::try_from(count).unwrap_or(u32::MAX)),
            );
        }
    }

    /// Check skipped bytes even when the visit does not request a suffix.
    fn gap(&mut self, cursor: &mut WriteCursor, text: JsoncText<'_>, to: Offset) -> Count {
        if to <= cursor.end {
            return Count::from(0_usize);
        }
        let start = cursor.end;
        let middle = whitespace_end(text, start, to);
        if middle < to && to <= offset(Count::from(text.0.len())) {
            self.diagnose(cursor, NameText::from(UNREAD_TEXT), middle, to);
        }
        cursor.end = to;
        Count::from(usize::from(middle > start) + usize::from(middle < to))
    }

    /// Visit the native tree in preorder, writing each compound exactly once.
    fn walk(
        &mut self,
        cursor: &mut WriteCursor,
        text: JsoncText<'_>,
        value: &Value<'_>,
        tokens: &[TokenAndRange<'_>],
    ) {
        match value {
            Value::Object(object) => {
                self.drain(cursor, text, tokens, start_of(object.range));
                let outer = self.enter(cursor, Piece::Object, start_of(object.range));
                for property in &object.properties {
                    self.drain(cursor, text, tokens, start_of(property.range));
                    let container = self.enter(cursor, Piece::Member, start_of(property.range));
                    self.walk(cursor, text, &property.value, tokens);
                    self.drain(cursor, text, tokens, end_of(property.range));
                    self.leave(cursor, container);
                }
                self.drain(cursor, text, tokens, end_of(object.range));
                self.leave(cursor, outer);
            }
            Value::Array(array) => {
                self.drain(cursor, text, tokens, start_of(array.range));
                let outer = self.enter(cursor, Piece::Array, start_of(array.range));
                for element in &array.elements {
                    self.walk(cursor, text, element, tokens);
                }
                self.drain(cursor, text, tokens, end_of(array.range));
                self.leave(cursor, outer);
            }
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_) => {}
        }
    }

    /// Project a native token stream, including the recovery scanner on parse errors.
    fn project<'a>(
        &mut self,
        content: JsoncText<'_>,
        length: Offset,
        scanned: impl Iterator<Item = TokenAndRange<'a>>,
        mut recovery: Option<Container>,
    ) {
        let mut end = Offset::from(0_u32);
        let mut slots = self.scratch.runs.iter().flat_map(|run| {
            (0..usize::from(run.count)).map(move |index| {
                let ordinal =
                    u32::from(run.first).saturating_add(u32::try_from(index).unwrap_or(u32::MAX));
                (run.parent, run.kind, ordinal)
            })
        });

        let tokens = scanned
            .map(Some)
            .chain(std::iter::once(None))
            .flat_map(|each| {
                let from = end;
                let start = each
                    .as_ref()
                    .map_or(length, |token| start_of(token.range))
                    .max(from);
                let middle = whitespace_end(content, from, start);
                end = each
                    .as_ref()
                    .map_or(length, |token| end_of(token.range))
                    .max(start);
                let token = each.map(|token| {
                    if let Scanned::String(decoded) = &token.token {
                        self.parser.view.record(
                            &mut self.scratch.decodings,
                            start,
                            end,
                            DecodedString(decoded),
                        );
                    }
                    (schemas::token_piece(&token.token), start, end)
                });
                [
                    (middle > from).then_some((Piece::Whitespace, from, middle)),
                    (middle < start).then_some((Piece::Unread, middle, start)),
                    token,
                ]
                .into_iter()
                .flatten()
            })
            .map_while(|(piece, start, end)| {
                // Recovery has no node pass. Assign one root slot per scanner piece.
                let slot = if let Some(root) = recovery.as_mut() {
                    let ordinal = u32::from(root.next);
                    root.next = ChildOrdinal::from(ordinal.saturating_add(1));
                    Some((root.id, root.kind, ordinal))
                } else {
                    slots.next()
                };
                debug_assert!(slot.is_some(), "JSON token without a parent slot");
                let (parent, container, index) = slot?;
                let kind = schemas::piece_kind(piece);
                let field = match container {
                    Kind::Node(Node::Member)
                        if index == 0 && kind == Kind::Token(Token::String) =>
                    {
                        Field::Name
                    }
                    Kind::Node(Node::Array | Node::JsonText | Node::Member)
                        if Valueness::from(kind) == Valueness::Value =>
                    {
                        Field::Value
                    }
                    Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => Field::None,
                };
                Some(TokenProjection {
                    parent,
                    ordinal: ChildOrdinal::from(index),
                    kind: KindBits::from(kind),
                    field: FieldCode::from(field),
                    span: ByteSpan { start, end },
                    text: TokenText::AsWritten,
                })
            });
        let _mixed = self.builder.materialize_tokens(tokens);
        debug_assert!(slots.next().is_none(), "JSON parent slot without a token");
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
        outcome: &mut Result<ParseResult<'_>, ParseError>,
        content: JsoncText<'_>,
        whole: Count,
        dialect: Dialect,
        demand: TokenDemand,
    ) {
        let length = offset(whole);
        if let Ok(parsed) = outcome.as_ref() {
            let tokens = parsed.tokens.as_deref().unwrap_or_default();
            if let Some(value) = &parsed.value {
                self.walk(cursor, content, value, tokens);
            }
            self.drain(cursor, content, tokens, length);
        }
        self.builder.leave_node(length);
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
        if demand == TokenDemand::WithTokens {
            if let Ok(parsed) = outcome {
                self.project(
                    content,
                    length,
                    parsed.tokens.take().into_iter().flatten(),
                    None,
                );
            } else {
                let mut scanner = Scanner::new(content.0, &scanning());
                let recovered = std::iter::from_fn(|| {
                    let Ok(Some(token)) = scanner.scan() else {
                        return None;
                    };
                    Some(TokenAndRange {
                        range: Range::new(scanner.token_start(), scanner.token_end()),
                        token,
                    })
                });
                self.project(content, length, recovered, Some(cursor.parent));
            }
        }
    }
}

/// Split a gap at the end of JSON whitespace, leaving malformed bytes intact.
fn whitespace_end(text: JsoncText<'_>, from: Offset, to: Offset) -> Offset {
    if from >= to {
        return from;
    }
    let start = usize::try_from(u32::from(from)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(to)).unwrap_or(usize::MAX);
    let blanks = text.0.get(start..end).map_or(0, |gap| {
        gap.len() - gap.trim_start_matches([' ', '\t', '\n', '\r']).len()
    });
    offset(Count::from(start.saturating_add(blanks)))
}
