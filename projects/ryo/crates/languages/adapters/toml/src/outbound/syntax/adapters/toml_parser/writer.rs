//! The writer of the adapter: converts `toml_parser` events into tree sink operations while reusing scratch buffers.

use super::constants::NOT_UTF8;
use super::constants::{DIGIT_SEPARATOR, FALSE_TEXT, NESTING, TRUE_TEXT};
use super::schemas;
use super::types::{DecodeOutcome, Decoding, TableReadPhase, TokenPart};
use super::types::{ParsedEvents, TomlText};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    DecodeBuffer, DecodedSlice, Decodings, DigitBuffer, HeldSpace, ParserScratch,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use std::fmt::{Debug, Display, Formatter, Result as FormatResult, Write as _};
use toml::value::Datetime;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::lexer::{Token as Lexeme, TokenKind};
use toml_parser::parser::{self, Event, EventKind, RecursionGuard};
use toml_parser::{ParseError, Raw, Source, Span};

/// The tree written into the writer of a file's tree, and where its last token ends.
struct Numbered<'w, Tree, V> {
    /// Worker operations for recording decoded tokens.
    view: &'w V,
    /// What the tree is written through.
    builder: &'w mut Tree,
    /// Where the last token written ends.
    end: Offset,
    /// The constructs open, the document first.
    open: &'w mut Vec<Kind>,
    /// What the library decoded of the tokens, kept beside the tree.
    decodings: &'w mut Decodings,
}

impl<'w, Tree: TreeRead, V: FileViewServicePort> Numbered<'w, Tree, V> {
    /// A tree written through `builder`, whose document node is open.
    fn new(
        view: &'w V,
        builder: &'w mut Tree,
        decodings: &'w mut Decodings,
        open: &'w mut Vec<Kind>,
    ) -> Self {
        open.clear();
        open.push(Kind::Node(Node::Toml));
        Self {
            view,
            decodings,
            builder,
            end: Offset::from(0_u32),
            open,
        }
    }

    /// The role `kind` has under the construct open.
    fn field(&self, kind: Kind) -> FieldCode {
        let parent = self.open.last().copied();
        FieldCode::from(parent.map_or(Field::None, |parent_kind| Field::from((parent_kind, kind))))
    }

    /// Writes the text no event spans before `to` as text the parser could not read.
    fn fill_to(&mut self, to: Offset) {
        if to > self.end {
            let field = self.field(Kind::Extra(Extra::Error));
            self.builder.token(
                types::kind_bits(Kind::Extra(Extra::Error)),
                field,
                self.end,
                to,
            );
            self.end = to;
        }
    }
}

impl<Tree: TreeRead, V: FileViewServicePort> Numbered<'_, Tree, V> {
    /// Where the last written token ends.
    fn end(&self) -> Offset {
        self.end
    }

    /// Open a construct after any gap tokens.
    fn enter(&mut self, kind: Kind, at: Offset) {
        self.fill_to(at);
        let field = self.field(kind);
        self.builder
            .enter_node(types::kind_bits(kind), field, at.max(self.end));
        self.open.push(kind);
    }

    /// Close the innermost open construct at the last token.
    fn leave(&mut self) {
        let end = self.end;
        self.builder.leave_node(end);
        let _: Option<Kind> = self.open.pop();
    }

    /// Cover any trailing bytes and close the document root.
    fn finish(&mut self, length: Offset) {
        self.fill_to(length);
        self.builder.leave_node(length);
    }

    /// Write a raw token after filling preceding gaps.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.fill_to(start);
        let start = start.max(self.end);
        let end = end.max(start);
        let field = self.field(kind);
        self.builder
            .token(types::kind_bits(kind), field, start, end);
        self.end = end;
    }

    /// Write a token and retain its decoded text for the relation readers.
    fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: DecodedSlice<'_>) {
        self.fill_to(start);
        let start = start.max(self.end);
        let end = end.max(start);
        let field = self.field(kind);
        self.builder
            .token(types::kind_bits(kind), field, start, end);
        self.view.record(self.decodings, start, end, text);
        self.end = end;
    }
}

/// Displays a finite `f64` using its shortest decimal round-trip representation (identical to `Debug`).
struct FloatDisplay(f64);

impl Display for FloatDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        Debug::fmt(&self.0, f)
    }
}

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Where a span of the parser starts.
fn start_of(span: Span) -> Offset {
    offset(Count::from(span.start()))
}

/// Where a span of the parser ends.
fn end_of(span: Span) -> Offset {
    offset(Count::from(span.end()))
}

/// The receiver of the parser's events: it writes them into the file tree as nodes and tokens.
struct EventWriter<'s, 'b, 'w, Tree, V> {
    /// The tree, and where its last token ends.
    tree: &'b mut Numbered<'w, Tree, V>,
    /// The text parsed, which an unquoted scalar's bytes are read from to decode it.
    source: Source<'s>,
    /// The constructs open, the document first.
    open: &'b mut Vec<Kind>,
    /// White space and text the parser could not read, met after a part of a key.
    held: &'b mut Vec<HeldSpace>,
    /// Whether a header is being read, so a key opens no key-value.
    reading: TableReadPhase,
    /// An empty token that waits for the next one.
    empty: Option<HeldSpace>,
    /// How many arrays and inline tables are open.
    depth: Count,
    /// How many the parser was told not to open, whose closing it still gives.
    refused: Count,
    /// The text the decoder writes into, reused across files.
    decode_buf: &'b mut DecodeBuffer,
    /// Reusable buffer for formatting scalar digits without separators.
    digit_buf: &'b mut DigitBuffer,
    /// What the library's decoder refused, which its recoverable parse leaves to the value's reader.
    refusals: Vec<ParseError>,
}

impl<Tree: TreeRead, V: FileViewServicePort> EventWriter<'_, '_, '_, Tree, V> {
    /// Consume one parser event immediately, without collecting an intermediate list.
    fn receive(&mut self, event: Event) {
        let span = event.span();
        let encoding = event.encoding();
        let kind = event.kind();
        match kind {
            EventKind::StdTableOpen => {
                self.header(Kind::Node(Node::StdTable), schemas::event_kind(kind), span);
            }
            EventKind::StdTableClose | EventKind::ArrayTableClose => {
                self.header_closed(schemas::event_kind(kind), span);
            }
            EventKind::ArrayTableOpen => {
                self.header(
                    Kind::Node(Node::ArrayTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::InlineTableOpen => {
                self.nest(
                    Kind::Node(Node::InlineTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::InlineTableClose => {
                self.unnest(
                    Kind::Node(Node::InlineTable),
                    schemas::event_kind(kind),
                    span,
                );
            }
            EventKind::ArrayOpen => {
                self.nest(Kind::Node(Node::Array), schemas::event_kind(kind), span);
            }
            EventKind::ArrayClose => {
                self.unnest(Kind::Node(Node::Array), schemas::event_kind(kind), span);
            }
            EventKind::SimpleKey => {
                let Decoding { said, .. } = self.decode(span, encoding, TokenPart::Key);
                if self.top() == Kind::Node(Node::Key) {
                    self.release();
                } else if self.reading == TableReadPhase::Header {
                    self.enter(Kind::Node(Node::Key), start_of(span));
                } else {
                    self.enter(Kind::Node(Node::Keyval), start_of(span));
                    self.enter(Kind::Node(Node::Key), start_of(span));
                }
                match encoding {
                    Some(quoted) => self.decoded(schemas::string_kind(quoted), span, said),
                    None => self.token(schemas::event_kind(kind), span),
                }
            }
            EventKind::KeySep => {
                self.release();
                self.token(schemas::event_kind(kind), span);
            }
            EventKind::KeyValSep => {
                if self.top() == Kind::Node(Node::Key) {
                    self.leave();
                }
                self.release();
                self.token(schemas::event_kind(kind), span);
            }
            EventKind::Scalar => {
                let Decoding { classified, said } = self.decode(span, encoding, TokenPart::Value);
                // A value left out is an empty scalar to the parser: it is no value.
                if span.is_empty() {
                    self.token(Kind::Extra(Extra::Error), span);
                } else if let Some(quoted) = encoding {
                    self.decoded(schemas::string_kind(quoted), span, said);
                } else {
                    self.scalar_value(classified, span, said);
                }
                self.value_ended();
            }
            EventKind::ValueSep => {
                self.close_entry();
                let separator = if self.top() == Kind::Node(Node::InlineTable) {
                    Token::InlineTableSep
                } else {
                    Token::ArraySep
                };
                self.token(Kind::Token(separator), span);
            }
            EventKind::Whitespace | EventKind::Error => {
                self.trivia(schemas::event_kind(kind), span);
            }
            EventKind::Comment | EventKind::Newline => {
                self.close_entry();
                self.token(schemas::event_kind(kind), span);
            }
        }
    }

    /// The kind of the innermost construct open: the document when none other is.
    fn top(&self) -> Kind {
        self.open.last().copied().unwrap_or(Kind::Node(Node::Toml))
    }

    /// Opens a construct at `at`, after any text before it the parser gave no event for: that text is not the construct's.
    fn enter(&mut self, kind: Kind, at: Offset) {
        self.tree.enter(kind, at);
        self.open.push(kind);
    }

    /// Closes the innermost construct open, after the tokens it holds; the document stays open.
    fn leave(&mut self) {
        self.flush();
        if self.open.len() > 1 {
            let _: Option<Kind> = self.open.pop();
            self.tree.leave();
        }
    }

    /// Writes a token of `kind` over `span`.
    fn token(&mut self, kind: Kind, span: Span) {
        self.write(HeldSpace {
            kind,
            start: start_of(span),
            end: end_of(span),
        });
    }

    /// Writes a token. The parser stands in for what is missing (a closing bracket) with an empty token where it noticed, and may
    /// give the text it could not read there afterwards: an empty token waits for the next one, so the tokens are written in the
    /// order of the file.
    fn write(&mut self, token: HeldSpace) {
        if token.start == token.end {
            self.flush();
            self.empty = Some(token);
            return;
        }
        if let Some(empty) = self.empty
            && empty.start <= token.start
        {
            self.flush();
        }
        self.put(token);
    }

    /// Writes the empty token that waits, where the tree has got to.
    fn flush(&mut self) {
        if let Some(mut empty) = self.empty.take() {
            empty.start = empty.start.max(self.tree.end());
            empty.end = empty.start;
            self.put(empty);
        }
    }

    /// Writes a token, and before it any text the parser gave no event for.
    fn put(&mut self, token: HeldSpace) {
        self.tree.token(token.kind, token.start, token.end);
    }

    /// Writes the white space and comments held after a part of a key.
    fn release(&mut self) {
        let count = self.held.len();
        for index in 0..count {
            if let Some(each) = self.held.get(index).copied() {
                self.write(each);
            }
        }
        self.held.clear();
    }

    /// Closes the key, and the key-value it is in, when the line or the entry ends before its value.
    fn close_entry(&mut self) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave();
            self.release();
        }
        if self.top() == Kind::Node(Node::Keyval) {
            self.leave();
        }
    }

    /// Closes everything below the document.
    fn close_all(&mut self) {
        self.release();
        while self.open.len() > 1 {
            self.leave();
        }
    }

    /// Closes the key-value whose value has just ended.
    fn value_ended(&mut self) {
        if self.top() == Kind::Node(Node::Keyval) {
            self.leave();
        }
    }

    /// Writes white space or text the parser could not read, or holds it when it comes after a part of a key, whose key may go on.
    fn trivia(&mut self, kind: Kind, span: Span) {
        if self.top() == Kind::Node(Node::Key) {
            self.held.push(HeldSpace {
                kind,
                start: start_of(span),
                end: end_of(span),
            });
        } else {
            self.token(kind, span);
        }
    }

    /// Opens a header of `kind` at its `bracket`, closing every construct open before it.
    fn header(&mut self, kind: Kind, bracket: Kind, span: Span) {
        self.close_all();
        self.enter(kind, start_of(span));
        self.token(bracket, span);
        self.reading = TableReadPhase::Header;
    }

    /// Writes the bracket of `kind` that ends a header, after closing its key.
    fn header_closed(&mut self, kind: Kind, span: Span) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave();
        }
        self.release();
        self.token(kind, span);
        self.reading = TableReadPhase::Entries;
    }

    /// Opens an array or an inline table, or, past the nesting the library reads, writes its opening as text the parser could not
    /// read. The parser guard skips its contents.
    fn nest(&mut self, kind: Kind, bracket: Kind, span: Span) {
        if usize::from(self.depth) >= usize::from(NESTING) {
            self.refused = Count::from(usize::from(self.refused).saturating_add(1));
            self.token(Kind::Extra(Extra::Error), span);
            return;
        }
        self.depth = Count::from(usize::from(self.depth).saturating_add(1));
        self.enter(kind, start_of(span));
        self.token(bracket, span);
    }

    /// Closes an array or an inline table.
    fn unnest(&mut self, kind: Kind, bracket: Kind, span: Span) {
        if usize::from(self.refused) > 0 {
            self.refused = Count::from(usize::from(self.refused).saturating_sub(1));
            self.token(Kind::Extra(Extra::Error), span);
            return;
        }
        self.close_entry();
        self.token(bracket, span);
        if self.top() == kind {
            self.leave();
            self.depth = Count::from(usize::from(self.depth).saturating_sub(1));
        }
        self.value_ended();
    }

    /// Decodes the key or string of `span` with the library's decoder, and records what it decoded when it read it cleanly.
    fn decode(&mut self, span: Span, encoding: Option<Encoding>, part: TokenPart) -> Decoding {
        let text = self
            .source
            .input()
            .get(span.start()..span.end())
            .unwrap_or_default();
        let raw = Raw::new_unchecked(text, encoding, span);
        let mut said = DecodeOutcome::Clean;
        let refusals = &mut self.refusals;
        let mut refused = |error: ParseError| {
            said = DecodeOutcome::Refused;
            refusals.push(error);
        };
        self.decode_buf.0.clear();
        let classified = if part == TokenPart::Key {
            raw.decode_key(&mut self.decode_buf.0, &mut refused);
            ScalarKind::String
        } else {
            raw.decode_scalar(&mut self.decode_buf.0, &mut refused)
        };
        Decoding { classified, said }
    }

    /// Writes the token of a quoted key or string the decoder read cleanly, with the text it decoded, or else as a plain token.
    fn decoded(&mut self, kind: Kind, span: Span, said: DecodeOutcome) {
        if said == DecodeOutcome::Refused || span.is_empty() {
            self.token(kind, span);
            return;
        }
        let (start, end) = (start_of(span), end_of(span));
        if let Some(empty) = self.empty
            && empty.start <= start
        {
            self.flush();
        }
        self.tree
            .decoded(kind, start, end, DecodedSlice(&self.decode_buf.0));
    }

    /// Writes an unquoted scalar: a boolean, an integer, a float or a date-time the decoder read cleanly with the value it decoded,
    /// the boolean as `true` or `false`, the integer in decimal, read from the digits the decoder kept in their radix as the `toml`
    /// crate reads them (`i64::from_str_radix`), the float in the shortest decimal form that reads back as it, from its digits without
    /// their underscores as the `toml` crate reads them, and the date-time as RFC 3339 writes it, as `toml_datetime` reads and writes
    /// it; an integer past the range TOML allows, a scalar the library does not read, and a string, as a plain token.
    fn scalar_value(&mut self, classified: ScalarKind, span: Span, said: DecodeOutcome) {
        let kind = schemas::scalar_kind(classified);
        if said != DecodeOutcome::Clean {
            self.token(kind, span);
            return;
        }
        let written = self
            .source
            .input()
            .get(span.start()..span.end())
            .unwrap_or_default();
        let formatted = match classified {
            ScalarKind::Boolean(value) => {
                self.decode_buf.0.clear();
                self.decode_buf
                    .0
                    .push_str(if value { TRUE_TEXT } else { FALSE_TEXT });
                true
            }
            // an integer TOML refuses (out of range) has no value: the token keeps its text and gets no decoded value
            ScalarKind::Integer(radix) => {
                if let Ok(value) = i64::from_str_radix(&self.decode_buf.0, radix.value()) {
                    self.decode_buf.0.clear();
                    write!(self.decode_buf.0, "{value}").is_ok()
                } else {
                    false
                }
            }
            // a float that does not read has no value: the token keeps its text and gets no decoded value
            ScalarKind::Float => {
                self.digit_buf.0.clear();
                for ch in written.chars() {
                    if ch != DIGIT_SEPARATOR {
                        self.digit_buf.0.push(ch);
                    }
                }
                if let Ok(value) = self.digit_buf.0.parse::<f64>() {
                    self.decode_buf.0.clear();
                    write!(self.decode_buf.0, "{}", FloatDisplay(value)).is_ok()
                } else {
                    false
                }
            }
            // a date-time that does not read has no value: the token keeps its text and gets no decoded value
            ScalarKind::DateTime => {
                if let Ok(value) = written.parse::<Datetime>() {
                    self.decode_buf.0.clear();
                    write!(self.decode_buf.0, "{value}").is_ok()
                } else {
                    false
                }
            }
            ScalarKind::String => false,
        };
        if formatted {
            self.decoded(kind, span, said);
        } else {
            self.token(kind, span);
        }
    }
}

/// The parser guard limits dotted key parts as well as recursive values. Keys are
/// flat in the syntax tree. Recover just their dots and spelling from the lexer
/// when the guard reports the rest of a long key as errors.
fn key_event(tokens: &[Lexeme], previous: EventKind, event: Event) -> Event {
    let span = event.span();
    let Ok(index) = tokens.binary_search_by_key(&span.start(), |token| token.span().start()) else {
        return event;
    };
    let Some(token) = tokens.get(index).filter(|token| token.span() == span) else {
        return event;
    };
    let kind = if previous == EventKind::SimpleKey && token.kind() == TokenKind::Dot {
        EventKind::KeySep
    } else if matches!(
        previous,
        EventKind::KeySep
            | EventKind::Newline
            | EventKind::StdTableOpen
            | EventKind::ArrayTableOpen
            | EventKind::InlineTableOpen
            | EventKind::ValueSep
    ) && (token.kind() == TokenKind::Atom || token.kind().encoding().is_some())
    {
        EventKind::SimpleKey
    } else {
        return event;
    };
    Event::new_unchecked(kind, token.kind().encoding(), span)
}

/// One event pass and its publication on the same numbered tree.
pub(super) struct TomlWriter<'w, Tree, I, S, V> {
    /// Worker recording this file.
    instruments: &'w I,
    /// The provider's UTF-8 reader.
    source: &'w S,
    /// Tree and decoded tokens retaining their common scratch.
    tree: Numbered<'w, Tree, V>,
    /// Parser constructs in flight.
    writer_open: &'w mut Vec<Kind>,
    /// Trivia pending the next key.
    held: &'w mut Vec<HeldSpace>,
    /// Scalar text scratch.
    decode_buf: &'w mut DecodeBuffer,
    /// Decimal formatting scratch.
    digit_buf: &'w mut DigitBuffer,
}

impl<'w, Tree: TreeRead, I: Instruments, S: Trees, V: FileViewServicePort<Instruments = I>>
    TomlWriter<'w, Tree, I, S, V>
{
    /// Bind one open document and the selected worker's buffers.
    pub(super) fn new(
        instruments: &'w I,
        source: &'w S,
        view: &'w V,
        builder: &'w mut Tree,
        scratch: &'w mut ParserScratch,
    ) -> Self {
        Self {
            instruments,
            source,
            tree: Numbered::new(
                view,
                builder,
                &mut scratch.decodings,
                &mut scratch.numbered_open,
            ),
            writer_open: &mut scratch.writer_open,
            held: &mut scratch.held,
            decode_buf: &mut scratch.decode_buf,
            digit_buf: &mut scratch.digit_buf,
        }
    }
    /// Populate the numbered tree and preserve the parser's diagnostics.
    pub(super) fn parse_events(&mut self, text: ByteSlice<'_>) -> ParsedEvents {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TomlWriter.parse_events)
        )));
        let writer_open = &mut *self.writer_open;
        let held = &mut *self.held;
        let decode_buf = &mut *self.decode_buf;
        let digit_buf = &mut *self.digit_buf;
        // TOML is UTF-8: the library reads the text up to the first byte that is not, and the rest is text it could not read.
        let readable_text = self.source.readable_text(text);
        let content = TomlText(<&str>::from(readable_text.0));
        let source = Source::new(content.0);
        let tokens = source.lex().into_vec();
        writer_open.clear();
        writer_open.push(Kind::Node(Node::Toml));
        held.clear();
        decode_buf.0.clear();
        digit_buf.0.clear();
        let mut writer = EventWriter {
            tree: &mut self.tree,
            source,
            open: writer_open,
            held,
            reading: TableReadPhase::Entries,
            empty: None,
            depth: Count::from(0_usize),
            refused: Count::from(0_usize),
            decode_buf,
            digit_buf,
            refusals: Vec::new(),
        };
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
                key_event(&tokens, previous, event)
            } else {
                event
            };
            if next.kind() != EventKind::Whitespace {
                previous = next.kind();
            }
            writer.receive(next);
        };
        let mut guard = RecursionGuard::new(&mut receive, u32::from(NESTING));
        parser::parse_document(&tokens, &mut guard, &mut |_: ParseError| {});
        writer.close_all();
        writer.flush();
        writer
            .tree
            .finish(offset(Count::from(<&[u8]>::from(text).len())));
        let reports = schemas::reports(content, &writer.refusals);
        let parsed = ParsedEvents {
            readable: Count::from(content.0.len()),
            reports,
        };
        self.instruments.leave(mark, &[]);
        parsed
    }
    /// Record syntax diagnostics and the final acceptance on this same destination.
    pub(super) fn publish(&mut self, parsed: ParsedEvents, bytes: Count) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TomlWriter.publish)
        )));
        let ParsedEvents { readable, reports } = parsed;
        let length = offset(bytes);
        let tree_writer = &mut *self.tree.builder;
        let accepted = reports.is_empty() && usize::from(readable) == usize::from(bytes);
        if usize::from(readable) < usize::from(bytes) {
            tree_writer.diagnose(offset(readable), length, NameText::from(NOT_UTF8));
        }
        for report in reports {
            tree_writer.diagnose(
                offset(report.start),
                offset(report.end),
                NameText::from(report.message.0.as_str()),
            );
        }
        tree_writer.set_syntax_acceptance(if accepted {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.instruments.leave(mark, &[]);
    }
}
