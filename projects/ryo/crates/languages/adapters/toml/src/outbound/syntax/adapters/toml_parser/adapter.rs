//! The syntax port, implemented with `toml_parser`, the parser of the `toml` crate, for TOML 1.1: its events are written straight
//! into the file tree, with no document built. The parser gives a flat stream of events, every byte of the file in one of them;
//! the adapter opens a node for each construct the events open (a table, a key-value, a key, an array, an inline table) and closes it
//! where the construct ends. White space and comments between the parts of a key stay in the key; those after its last part are
//! written after the key is closed. Arrays and inline tables nest no deeper than the `toml` crate reads, and the parser is told to
//! stop there.
//!
//! What the library says of the document is its diagnostics: the `toml` crate's recoverable parse reads the same text and reports
//! every error of syntax and of meaning (a duplicate key, a table defined twice, an inline table extended, a date that is none), each
//! where it is, and a document it finds no error in is read as values, which says what is wrong with a number. The library's decoder reads every key and string; what it decodes cleanly is recorded for the readers of the file.
//! The library's names stop here; what leaves is the language's own `Kind`.

use super::constants::{
    DIGIT_SEPARATOR, FALSE_TEXT, NESTING, NOT_UTF8, SOFT_CAP_PARSER_STACK,
    SOFT_CAP_PARSER_TEXT_BYTES, TRUE_TEXT,
};
use super::schemas;
use super::types::{
    Container, DecodeOutcome, Decoding, HeldSpace, Lexeme, ParsedEvents, TableReadPhase, TokenPart,
    TomlParserBuffers, TomlText, WriteCursor,
};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedSlice, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, Position, TokenDemand, TokenProjection, TokenText,
};
use std::fmt::{Debug, Display, Formatter, Result as FormatResult, Write as _};
use toml::value::Datetime;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::parser::{self, Event, EventKind, RecursionGuard};
use toml_parser::{ParseError, Raw, Source, Span};

/// Displays a finite `f64` using its shortest decimal round-trip representation (identical to `Debug`).
struct FloatDisplay(f64);

impl Display for FloatDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        Debug::fmt(&self.0, f)
    }
}

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

/// Releases oversized adapter-owned buffers after one file while keeping ordinary capacities.
fn reset_adapter_buffers(buffers: &mut TomlParserBuffers) {
    let stack_cap = Count::from(SOFT_CAP_PARSER_STACK);
    clear_and_shrink_vec(&mut buffers.open, stack_cap);
    clear_and_shrink_vec(&mut buffers.held, stack_cap);
    clear_and_shrink_vec(&mut buffers.lexemes, stack_cap);
    for buf in [&mut buffers.decode_buf.0, &mut buffers.digit_buf.0] {
        buf.clear();
        if buf.capacity() > SOFT_CAP_PARSER_TEXT_BYTES {
            buf.shrink_to(SOFT_CAP_PARSER_TEXT_BYTES);
        }
    }
}

/// The `toml_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxTomlParserAdapter<I, S, V> {
    /// The worker's measurement kit.
    instruments: I,
    /// Source prefix reader selected by the worker.
    source: S,
    /// Token decoder storage selected for this worker.
    view: V,
}

impl<I, S, V> SyntaxTomlParserAdapter<I, S, V> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V, source: S) -> Self {
        Self {
            instruments,
            source,
            view,
        }
    }
}

impl<I: Instruments, S: Trees + Send + Sync + 'static, V: FileViewServicePort<Instruments = I>>
    SyntaxReadServicePort<I> for SyntaxTomlParserAdapter<I, S, V>
{
    type Scratch = ParserScratch<TomlParserBuffers>;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxTomlParserReader<'a, Tree, I, S, V>;
}

/// The worker and output writer for this visit.
pub(super) struct SyntaxTomlParserReader<'a, Tree, I, S, V> {
    /// Shared parser configuration.
    parser: &'a SyntaxTomlParserAdapter<I, S, V>,
    /// Engine destination for this visit.
    builder: &'a mut Tree,
    /// Only the parser owns these buffers during this visit.
    scratch: &'a mut ParserScratch<TomlParserBuffers>,
}

impl<'a, Tree, I, S, V>
    From<(
        &'a SyntaxTomlParserAdapter<I, S, V>,
        &'a mut Tree,
        &'a mut ParserScratch<TomlParserBuffers>,
    )> for SyntaxTomlParserReader<'a, Tree, I, S, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxTomlParserAdapter<I, S, V>,
            &'a mut Tree,
            &'a mut ParserScratch<TomlParserBuffers>,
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
    S: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> SyntaxTomlParserReader<'_, Tree, I, S, V>
{
    /// Advance the mixed sibling cursor when entering a child node.
    fn open_node(&mut self, kind: Kind, start: Offset) {
        let field = self.field(kind);
        let id = Position::from(u32::try_from(self.builder.kind_codes().len()).unwrap_or(u32::MAX));
        if let Some(parent) = self.scratch.adapter.open.last_mut() {
            parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
        }
        self.builder
            .enter_node(types::kind_bits(kind), field, start);
        self.scratch.adapter.open.push(Container {
            kind,
            id,
            next: ChildOrdinal::from(0),
        });
    }

    /// Retain only the requested parser leaves. Node events go directly to the writer.
    fn lexeme(&mut self, kind: Kind, end: Offset) {
        if self.builder.token_demand() == TokenDemand::WithTokens
            && let Some(parent) = self.scratch.adapter.open.last_mut()
        {
            self.scratch.adapter.lexemes.push(Lexeme {
                parent: parent.id,
                ordinal: parent.next,
                container: parent.kind,
                kind,
                end,
            });
            parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
        }
    }
    /// The role `kind` has under the construct open.
    fn field(&self, kind: Kind) -> FieldCode {
        let parent = self.scratch.adapter.open.last().map(|frame| frame.kind);
        FieldCode::from(parent.map_or(Field::None, |parent_kind| Field::from((parent_kind, kind))))
    }

    /// Writes the text no event spans before `to` as text the parser could not read.
    fn fill_to(&mut self, cursor: &mut WriteCursor, to: Offset) {
        if to > cursor.end {
            self.lexeme(Kind::Extra(Extra::Error), to);
            cursor.end = to;
        }
    }

    /// Open a construct in the numbered tree after any gap tokens.
    fn enter(&mut self, cursor: &mut WriteCursor, kind: Kind, at: Offset) {
        self.fill_to(cursor, at);
        self.open_node(kind, at.max(cursor.end));
    }

    /// Cover any trailing bytes and close the document root.
    fn numbered_finish(&mut self, cursor: &mut WriteCursor, length: Offset) {
        self.fill_to(cursor, length);
        self.builder.leave_node(length);
    }

    /// Write a raw token after filling preceding gaps.
    fn numbered_token(&mut self, cursor: &mut WriteCursor, kind: Kind, start: Offset, end: Offset) {
        self.fill_to(cursor, start);
        let start = start.max(cursor.end);
        let end = end.max(start);
        self.lexeme(kind, end);
        cursor.end = end;
    }

    /// Consume one parser event immediately, without collecting an intermediate list.
    fn receive(
        &mut self,
        cursor: &mut WriteCursor,
        source: &Source<'_>,
        refusals: &mut Vec<ParseError>,
        event: Event,
    ) {
        let span = event.span();
        let encoding = event.encoding();
        let kind = event.kind();
        match kind {
            EventKind::StdTableOpen => {
                self.header(
                    cursor,
                    Kind::Node(Node::StdTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::StdTableClose | EventKind::ArrayTableClose => {
                self.header_closed(cursor, schemas::event_kind(kind), span);
            }
            EventKind::ArrayTableOpen => {
                self.header(
                    cursor,
                    Kind::Node(Node::ArrayTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::InlineTableOpen => {
                self.nest(
                    cursor,
                    Kind::Node(Node::InlineTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::InlineTableClose => {
                self.unnest(
                    cursor,
                    Kind::Node(Node::InlineTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::ArrayOpen => {
                self.nest(
                    cursor,
                    Kind::Node(Node::Array),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::ArrayClose => {
                self.unnest(
                    cursor,
                    Kind::Node(Node::Array),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::SimpleKey => {
                self.simple_key(cursor, source, refusals, span, encoding, kind);
            }
            EventKind::KeySep => {
                self.release(cursor);
                self.token(cursor, schemas::event_kind(kind), span);
            }
            EventKind::KeyValSep => {
                if self.top() == Kind::Node(Node::Key) {
                    self.leave(cursor);
                }
                self.release(cursor);
                self.token(cursor, schemas::event_kind(kind), span);
            }
            EventKind::Scalar => {
                self.scalar(cursor, source, refusals, span, encoding);
            }
            EventKind::ValueSep => {
                self.close_entry(cursor);
                let separator = if self.top() == Kind::Node(Node::InlineTable) {
                    Token::InlineTableSep
                } else {
                    Token::ArraySep
                };
                self.token(cursor, Kind::Token(separator), span);
            }
            EventKind::Whitespace | EventKind::Error => {
                self.trivia(cursor, schemas::event_kind(kind), span);
            }
            EventKind::Comment | EventKind::Newline => {
                self.close_entry(cursor);
                self.token(cursor, schemas::event_kind(kind), span);
            }
        }
    }

    /// Writes one key part, opening its key or key-value node when needed.
    fn simple_key(
        &mut self,
        cursor: &mut WriteCursor,
        source: &Source<'_>,
        refusals: &mut Vec<ParseError>,
        span: Span,
        encoding: Option<Encoding>,
        kind: EventKind,
    ) {
        let Decoding { said, .. } = self.decode(source, refusals, span, encoding, TokenPart::Key);
        if self.top() == Kind::Node(Node::Key) {
            self.release(cursor);
        } else if cursor.reading == TableReadPhase::Header {
            self.enter(cursor, Kind::Node(Node::Key), schemas::start_of(span));
        } else {
            self.enter(cursor, Kind::Node(Node::Keyval), schemas::start_of(span));
            self.enter(cursor, Kind::Node(Node::Key), schemas::start_of(span));
        }
        match encoding {
            Some(quoted) => self.decoded(cursor, schemas::string_kind(quoted), span, said),
            None => self.token(cursor, schemas::event_kind(kind), span),
        }
    }

    /// Writes one scalar value and closes its enclosing key-value node.
    fn scalar(
        &mut self,
        cursor: &mut WriteCursor,
        source: &Source<'_>,
        refusals: &mut Vec<ParseError>,
        span: Span,
        encoding: Option<Encoding>,
    ) {
        let Decoding { classified, said } =
            self.decode(source, refusals, span, encoding, TokenPart::Value);
        // A value left out is an empty scalar to the parser: it is no value.
        if span.is_empty() {
            self.token(cursor, Kind::Extra(Extra::Error), span);
        } else if let Some(quoted) = encoding {
            self.decoded(cursor, schemas::string_kind(quoted), span, said);
        } else {
            self.scalar_value(cursor, source, classified, span, said);
        }
        self.value_ended(cursor);
    }

    /// The kind of the innermost construct open: the document when none other is.
    fn top(&self) -> Kind {
        self.scratch
            .adapter
            .open
            .last()
            .map_or(Kind::Node(Node::Toml), |frame| frame.kind)
    }

    /// Closes the innermost construct open, after the tokens it holds; the document stays open.
    fn leave(&mut self, cursor: &mut WriteCursor) {
        self.flush(cursor);
        if self.scratch.adapter.open.len() > 1 {
            let _: Option<Container> = self.scratch.adapter.open.pop();
            self.builder.leave_node(cursor.end);
        }
    }

    /// Writes a token of `kind` over `span`.
    fn token(&mut self, cursor: &mut WriteCursor, kind: Kind, span: Span) {
        self.write(
            cursor,
            HeldSpace {
                kind,
                start: schemas::start_of(span),
                end: schemas::end_of(span),
            },
        );
    }

    /// Writes a token. The parser stands in for what is missing (a closing bracket) with an empty token where it noticed, and may
    /// give the text it could not read there afterwards: an empty token waits for the next one, so the tokens are written in the
    /// order of the file.
    fn write(&mut self, cursor: &mut WriteCursor, token: HeldSpace) {
        if token.start == token.end {
            self.flush(cursor);
            cursor.empty = Some(token);
            return;
        }
        if let Some(empty) = cursor.empty
            && empty.start <= token.start
        {
            self.flush(cursor);
        }
        self.put(cursor, token);
    }

    /// Writes the empty token that waits, where the tree has got to.
    fn flush(&mut self, cursor: &mut WriteCursor) {
        if let Some(mut empty) = cursor.empty.take() {
            empty.start = empty.start.max(cursor.end);
            empty.end = empty.start;
            self.put(cursor, empty);
        }
    }

    /// Writes a token, and before it any text the parser gave no event for.
    fn put(&mut self, cursor: &mut WriteCursor, token: HeldSpace) {
        self.numbered_token(cursor, token.kind, token.start, token.end);
    }

    /// Writes the white space and comments held after a part of a key.
    fn release(&mut self, cursor: &mut WriteCursor) {
        let count = self.scratch.adapter.held.len();
        for index in 0..count {
            if let Some(each) = self.scratch.adapter.held.get(index).copied() {
                self.write(cursor, each);
            }
        }
        self.scratch.adapter.held.clear();
    }

    /// Closes the key, and the key-value it is in, when the line or the entry ends before its value.
    fn close_entry(&mut self, cursor: &mut WriteCursor) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave(cursor);
            self.release(cursor);
        }
        if self.top() == Kind::Node(Node::Keyval) {
            self.leave(cursor);
        }
    }

    /// Closes everything below the document.
    fn close_all(&mut self, cursor: &mut WriteCursor) {
        self.release(cursor);
        while self.scratch.adapter.open.len() > 1 {
            self.leave(cursor);
        }
    }

    /// Closes the key-value whose value has just ended.
    fn value_ended(&mut self, cursor: &mut WriteCursor) {
        if self.top() == Kind::Node(Node::Keyval) {
            self.leave(cursor);
        }
    }

    /// Writes white space or text the parser could not read, or holds it when it comes after a part of a key, whose key may go on.
    fn trivia(&mut self, cursor: &mut WriteCursor, kind: Kind, span: Span) {
        if self.top() == Kind::Node(Node::Key) {
            self.scratch.adapter.held.push(HeldSpace {
                kind,
                start: schemas::start_of(span),
                end: schemas::end_of(span),
            });
        } else {
            self.token(cursor, kind, span);
        }
    }

    /// Opens a header of `kind` at its `bracket`, closing every construct open before it.
    fn header(&mut self, cursor: &mut WriteCursor, kind: Kind, bracket: Kind, span: Span) {
        self.close_all(cursor);
        self.enter(cursor, kind, schemas::start_of(span));
        self.token(cursor, bracket, span);
        cursor.reading = TableReadPhase::Header;
    }

    /// Writes the bracket of `kind` that ends a header, after closing its key.
    fn header_closed(&mut self, cursor: &mut WriteCursor, kind: Kind, span: Span) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave(cursor);
        }
        self.release(cursor);
        self.token(cursor, kind, span);
        cursor.reading = TableReadPhase::Entries;
    }

    /// Opens an array or an inline table, or, past the nesting the library reads, writes its opening as text the parser could not
    /// read. The parser guard skips its contents.
    fn nest(&mut self, cursor: &mut WriteCursor, kind: Kind, bracket: Kind, span: Span) {
        if usize::from(cursor.depth) >= usize::from(NESTING) {
            cursor.refused = Count::from(usize::from(cursor.refused).saturating_add(1));
            self.token(cursor, Kind::Extra(Extra::Error), span);
            return;
        }
        cursor.depth = Count::from(usize::from(cursor.depth).saturating_add(1));
        self.enter(cursor, kind, schemas::start_of(span));
        self.token(cursor, bracket, span);
    }

    /// Closes an array or an inline table.
    fn unnest(&mut self, cursor: &mut WriteCursor, kind: Kind, bracket: Kind, span: Span) {
        if usize::from(cursor.refused) > 0 {
            cursor.refused = Count::from(usize::from(cursor.refused).saturating_sub(1));
            self.token(cursor, Kind::Extra(Extra::Error), span);
            return;
        }
        self.close_entry(cursor);
        self.token(cursor, bracket, span);
        if self.top() == kind {
            self.leave(cursor);
            cursor.depth = Count::from(usize::from(cursor.depth).saturating_sub(1));
        }
        self.value_ended(cursor);
    }

    /// Decodes the key or string of `span` with the library's decoder, and records what it decoded when it read it cleanly.
    fn decode(
        &mut self,
        source: &Source<'_>,
        refusals: &mut Vec<ParseError>,
        span: Span,
        encoding: Option<Encoding>,
        part: TokenPart,
    ) -> Decoding {
        let text = source
            .input()
            .get(span.start()..span.end())
            .unwrap_or_default();
        let raw = Raw::new_unchecked(text, encoding, span);
        let mut said = DecodeOutcome::Clean;
        let mut refused = |error: ParseError| {
            said = DecodeOutcome::Refused;
            refusals.push(error);
        };
        self.scratch.adapter.decode_buf.0.clear();
        let classified = if part == TokenPart::Key {
            raw.decode_key(&mut self.scratch.adapter.decode_buf.0, &mut refused);
            ScalarKind::String
        } else {
            raw.decode_scalar(&mut self.scratch.adapter.decode_buf.0, &mut refused)
        };
        Decoding { classified, said }
    }

    /// Writes the token of a quoted key or string the decoder read cleanly, with the text it decoded, or else as a plain token.
    fn decoded(&mut self, cursor: &mut WriteCursor, kind: Kind, span: Span, said: DecodeOutcome) {
        if said == DecodeOutcome::Refused || span.is_empty() {
            self.token(cursor, kind, span);
            return;
        }
        let (start, end) = (schemas::start_of(span), schemas::end_of(span));
        if let Some(empty) = cursor.empty
            && empty.start <= start
        {
            self.flush(cursor);
        }
        self.fill_to(cursor, start);
        let from = cursor.end;
        self.numbered_token(cursor, kind, start, end);
        if self.builder.token_demand() == TokenDemand::WithTokens {
            self.parser.view.record(
                &mut self.scratch.decodings,
                from,
                cursor.end,
                DecodedSlice(&self.scratch.adapter.decode_buf.0),
            );
        }
    }

    /// Writes an unquoted scalar: a boolean, an integer, a float or a date-time the decoder read cleanly with the value it decoded,
    /// the boolean as `true` or `false`, the integer in decimal, read from the digits the decoder kept in their radix as the `toml`
    /// crate reads them (`i64::from_str_radix`), the float in the shortest decimal form that reads back as it, from its digits without
    /// their underscores as the `toml` crate reads them, and the date-time as RFC 3339 writes it, as `toml_datetime` reads and writes
    /// it; an integer past the range TOML allows, a scalar the library does not read, and a string, as a plain token.
    fn scalar_value(
        &mut self,
        cursor: &mut WriteCursor,
        source: &Source<'_>,
        classified: ScalarKind,
        span: Span,
        said: DecodeOutcome,
    ) {
        let kind = schemas::scalar_kind(classified);
        if said != DecodeOutcome::Clean || self.builder.token_demand() == TokenDemand::NodesOnly {
            self.token(cursor, kind, span);
            return;
        }
        let written = source
            .input()
            .get(span.start()..span.end())
            .unwrap_or_default();
        let formatted = match classified {
            ScalarKind::Boolean(value) => {
                self.scratch.adapter.decode_buf.0.clear();
                self.scratch.adapter.decode_buf.0.push_str(if value {
                    TRUE_TEXT
                } else {
                    FALSE_TEXT
                });
                true
            }
            // an integer TOML refuses (out of range) has no value: the token keeps its text and gets no decoded value
            ScalarKind::Integer(radix) => {
                if let Ok(value) =
                    i64::from_str_radix(&self.scratch.adapter.decode_buf.0, radix.value())
                {
                    self.scratch.adapter.decode_buf.0.clear();
                    write!(self.scratch.adapter.decode_buf.0, "{value}").is_ok()
                } else {
                    false
                }
            }
            // a float that does not read has no value: the token keeps its text and gets no decoded value
            ScalarKind::Float => {
                self.scratch.adapter.digit_buf.0.clear();
                for ch in written.chars() {
                    if ch != DIGIT_SEPARATOR {
                        self.scratch.adapter.digit_buf.0.push(ch);
                    }
                }
                if let Ok(value) = self.scratch.adapter.digit_buf.0.parse::<f64>() {
                    self.scratch.adapter.decode_buf.0.clear();
                    write!(self.scratch.adapter.decode_buf.0, "{}", FloatDisplay(value)).is_ok()
                } else {
                    false
                }
            }
            // a date-time that does not read has no value: the token keeps its text and gets no decoded value
            ScalarKind::DateTime => {
                if let Ok(value) = written.parse::<Datetime>() {
                    self.scratch.adapter.decode_buf.0.clear();
                    write!(self.scratch.adapter.decode_buf.0, "{value}").is_ok()
                } else {
                    false
                }
            }
            ScalarKind::String => false,
        };
        if formatted {
            self.decoded(cursor, kind, span, said);
        } else {
            self.token(cursor, kind, span);
        }
    }

    /// Populate the numbered tree and preserve the parser's diagnostics.
    fn parse_events(&mut self, text: ByteSlice<'_>) -> ParsedEvents {
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxTomlParserReader.parse_events)
        )));

        self.scratch.adapter.held.clear();
        self.scratch.adapter.decode_buf.0.clear();
        self.scratch.adapter.digit_buf.0.clear();
        let mut cursor = WriteCursor {
            end: Offset::from(0_u32),
            reading: TableReadPhase::Entries,
            empty: None,
            depth: Count::from(0_usize),
            refused: Count::from(0_usize),
        };
        // TOML is UTF-8: the library reads the text up to the first byte that is not, and the rest is text it could not read.
        let readable_text = self.parser.source.readable_text(text);
        let content = TomlText(<&str>::from(readable_text.0));
        let source = Source::new(content.0);
        let tokens = source.lex().into_vec();
        let mut refusals = Vec::new();
        // The event pass builds the tree; what it reports, the recoverable parse below reports too, with what it means.
        // The guard counts key parts until an equals sign or a header close, even
        // across a malformed line. Only recover tokens in a real key position.
        let mut key_parts = 0_usize;
        let mut previous = EventKind::Newline;
        let mut receive = |event: Event| {
            if event.kind() == EventKind::SimpleKey {
                key_parts = key_parts.saturating_add(1);
            }
            if matches!(
                event.kind(),
                EventKind::KeyValSep | EventKind::StdTableClose | EventKind::ArrayTableClose
            ) {
                key_parts = 0;
            }
            let next = if event.kind() == EventKind::Error && key_parts > usize::from(NESTING) {
                schemas::key_event(&tokens, previous, event)
            } else {
                event
            };
            if next.kind() != EventKind::Whitespace {
                previous = next.kind();
            }
            self.receive(&mut cursor, &source, &mut refusals, next);
        };
        let mut guard = RecursionGuard::new(&mut receive, u32::from(NESTING));
        parser::parse_document(&tokens, &mut guard, &mut |_: ParseError| {});
        self.close_all(&mut cursor);
        self.flush(&mut cursor);
        self.numbered_finish(
            &mut cursor,
            schemas::offset(Count::from(<&[u8]>::from(text).len())),
        );
        let reports = schemas::reports(content, &refusals);
        let parsed = ParsedEvents {
            readable: Count::from(content.0.len()),
            reports,
        };
        self.parser.instruments.leave(mark, &[]);
        parsed
    }

    /// Record syntax diagnostics and the final acceptance on this same destination.
    fn publish(&mut self, parsed: ParsedEvents, bytes: Count) {
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxTomlParserReader.publish)
        )));
        let ParsedEvents { readable, reports } = parsed;
        let length = schemas::offset(bytes);
        let accepted = reports.is_empty() && usize::from(readable) == usize::from(bytes);
        if usize::from(readable) < usize::from(bytes) {
            self.builder
                .diagnose(schemas::offset(readable), length, NameText::from(NOT_UTF8));
        }
        for report in reports {
            self.builder.diagnose(
                schemas::offset(report.start),
                schemas::offset(report.end),
                NameText::from(report.message.0.as_str()),
            );
        }
        self.builder.set_syntax_acceptance(if accepted {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
    }
}

/// Bound parser storage to this read, including unwinding through a callback.
struct ReadGuard<'a>(&'a mut ParserScratch<TomlParserBuffers>);

impl Drop for ReadGuard<'_> {
    fn drop(&mut self) {
        reset_adapter_buffers(&mut self.0.adapter);
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    S: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> BoundSyntaxServicePort for SyntaxTomlParserReader<'_, Tree, I, S, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let guard = ReadGuard(self.scratch);
        let mut reader = SyntaxTomlParserReader {
            parser: self.parser,
            builder: self.builder,
            scratch: guard.0,
        };
        let demand = reader.builder.token_demand();
        reader.builder.defer_tokens();
        reader.scratch.decodings.places.clear();
        reader.scratch.decodings.text.0.clear();
        let bytes: &[u8] = request.source.into();
        let mark = reader.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxTomlParserAdapter.read)
        )));
        reader.open_node(Kind::Node(Node::Toml), Offset::from(0_u32));
        let parsed = reader.parse_events(request.source);

        if demand == TokenDemand::WithTokens {
            let mut start = Offset::from(0_u32);
            let tokens = reader.scratch.adapter.lexemes.drain(..).map(|leaf| {
                let span = ByteSpan {
                    start,
                    end: leaf.end,
                };
                start = leaf.end;
                TokenProjection {
                    parent: leaf.parent,
                    ordinal: leaf.ordinal,
                    kind: types::kind_bits(leaf.kind),
                    field: FieldCode::from(Field::from((leaf.container, leaf.kind))),
                    span,
                    text: TokenText::AsWritten,
                }
            });
            let _mixed = reader.builder.materialize_tokens(tokens);
        }
        reader.publish(parsed, Count::from(bytes.len()));
        reader.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}
