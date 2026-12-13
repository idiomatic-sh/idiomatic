//! The writer of the adapter: converts `toml_parser` events into tree sink operations while reusing scratch buffers.

use super::super::constants::{DIGIT_SEPARATOR, FALSE_TEXT, NESTING, TRUE_TEXT};
use super::super::schemas::{event_kind, offset, reports, scalar_kind, string_kind};
use super::super::types::{DecodeOutcome, Decoding, Opened, TableReadPhase, TokenPart};
use super::super::types::{ParsedEvents, TomlText};
use super::super::walk::service::{TreeSink, Walk};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{DecodeBuffer, DecodedSlice, DigitBuffer, HeldSpace};
use crate::domain::file_view::types::{Decodings, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::FileTreeWriter;
use ryo_language::{ByteSlice, Trees};
use ryo_language::{Count, Offset};
use std::fmt::{Debug, Display, Formatter, Write as _};
use toml_parser::ErrorSink;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::parser::{EventKind, EventReceiver, parse_document};
use toml_parser::{ParseError, Raw, Source, Span};

/// Displays a finite `f64` using its shortest decimal round-trip representation (identical to `Debug`).
struct FloatDisplay(f64);

impl Display for FloatDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(&self.0, f)
    }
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
struct EventWriter<'s, 'b, T: TreeSink> {
    /// The tree, and where its last token ends.
    tree: T,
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

impl<T: TreeSink> EventWriter<'_, '_, T> {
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
    /// read and tells the parser to stop.
    fn nest(&mut self, kind: Kind, bracket: Kind, span: Span) -> Opened {
        if usize::from(self.depth) >= usize::from(NESTING) {
            self.refused = Count::from(usize::from(self.refused).saturating_add(1));
            self.token(Kind::Extra(Extra::Error), span);
            return Opened::Refused;
        }
        self.depth = Count::from(usize::from(self.depth).saturating_add(1));
        self.enter(kind, start_of(span));
        self.token(bracket, span);
        Opened::Opened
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
        let kind = scalar_kind(classified);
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
                if let Ok(value) = written.parse::<toml::value::Datetime>() {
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

impl<T: TreeSink> EventReceiver for EventWriter<'_, '_, T> {
    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn std_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.header(
            Kind::Node(Node::StdTable),
            event_kind(EventKind::StdTableOpen),
            span,
        );
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn std_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.header_closed(event_kind(EventKind::StdTableClose), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn array_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.header(
            Kind::Node(Node::ArrayTable),
            event_kind(EventKind::ArrayTableOpen),
            span,
        );
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn array_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.header_closed(event_kind(EventKind::ArrayTableClose), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn inline_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.nest(
            Kind::Node(Node::InlineTable),
            event_kind(EventKind::InlineTableOpen),
            span,
        ) == Opened::Opened
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn inline_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.unnest(
            Kind::Node(Node::InlineTable),
            event_kind(EventKind::InlineTableClose),
            span,
        );
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn array_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.nest(
            Kind::Node(Node::Array),
            event_kind(EventKind::ArrayOpen),
            span,
        ) == Opened::Opened
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn array_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.unnest(
            Kind::Node(Node::Array),
            event_kind(EventKind::ArrayClose),
            span,
        );
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn simple_key(&mut self, span: Span, encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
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
            Some(quoted) => self.decoded(string_kind(quoted), span, said),
            None => self.token(event_kind(EventKind::SimpleKey), span),
        }
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn key_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.release();
        self.token(event_kind(EventKind::KeySep), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn key_val_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave();
        }
        self.release();
        self.token(event_kind(EventKind::KeyValSep), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn scalar(&mut self, span: Span, encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        let Decoding { classified, said } = self.decode(span, encoding, TokenPart::Value);
        // A value left out is an empty scalar to the parser: it is no value.
        if span.is_empty() {
            self.token(Kind::Extra(Extra::Error), span);
        } else if let Some(quoted) = encoding {
            self.decoded(string_kind(quoted), span, said);
        } else {
            self.scalar_value(classified, span, said);
        }
        self.value_ended();
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn value_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close_entry();
        let separator = if self.top() == Kind::Node(Node::InlineTable) {
            Token::InlineTableSep
        } else {
            Token::ArraySep
        };
        self.token(Kind::Token(separator), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn whitespace(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.trivia(event_kind(EventKind::Whitespace), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn comment(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close_entry();
        self.token(event_kind(EventKind::Comment), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn newline(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close_entry();
        self.token(event_kind(EventKind::Newline), span);
    }

    // ignore: idiomatic.arch/no-dyn-trait - toml_parser::parser::EventReceiver upstream trait signature takes &mut dyn ErrorSink
    fn error(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.trivia(event_kind(EventKind::Error), span);
    }
}

/// The event pass bound to the provider's text reader and numbered tree writer.
#[derive(Debug)]
pub(in crate::outbound::syntax) struct TomlWriterService<I, U, W> {
    /// Kit shared with the syntax adapter.
    instruments: I,
    /// Reads the valid UTF-8 prefix.
    source: U,
    /// Binds the numbered tree and publishes parser diagnostics.
    walk: W,
}

impl<I: ryo_language::Instruments, U, W> TomlWriterService<I, U, W> {
    /// Bind all dependencies once, before the first file.
    pub(in crate::outbound::syntax) const fn new(instruments: I, source: U, walk: W) -> Self {
        Self {
            instruments,
            source,
            walk,
        }
    }
}

/// Write the parser events for a single document.
pub(crate) trait ParseEvents<I: ryo_language::Instruments> {
    /// Complete the numbered tree and publish diagnostics.
    fn parse_events(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_, I>,
    );
}

impl<I: ryo_language::Instruments, U: Trees, W: Walk<I>> ParseEvents<I>
    for TomlWriterService<I, U, W>
{
    fn parse_events(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let ParserScratch {
            writer_open,
            held,
            decode_buf,
            digit_buf,
            numbered_open,
        } = scratch;
        let tree = self.walk.open(builder, decodings, numbered_open);
        // Keep the original TomlPasses.parse_events point for existing replays and timing series.
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TomlPasses.parse_events)
            )));
        // TOML is UTF-8: the library reads the text up to the first byte that is not, and the rest is text it could not read.
        let readable_text = self.source.readable_text(ByteSlice::from(text.0));
        let content = TomlText(<&str>::from(readable_text.0));
        let source = Source::new(content.0);
        let tokens = source.lex().into_vec();
        writer_open.clear();
        writer_open.push(Kind::Node(Node::Toml));
        held.clear();
        decode_buf.0.clear();
        digit_buf.0.clear();
        let mut writer = EventWriter {
            tree,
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
        parse_document(&tokens, &mut writer, &mut |_: ParseError| {});
        writer.close_all();
        writer.flush();
        writer.tree.finish(offset(Count::from(text.0.len())));
        let reports = reports(content, &writer.refusals);
        let parsed = ParsedEvents {
            readable: Count::from(content.0.len()),
            reports,
        };
        self.instruments.leave(mark, &[]);
        writer.tree.publish(parsed, Count::from(text.0.len()));
    }
}
