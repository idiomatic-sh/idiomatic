//! The writer of the adapter: converts `toml_parser` events into tree sink operations while reusing scratch buffers.

use super::super::constants::{DIGIT_SEPARATOR, FALSE_TEXT, NESTING, TRUE_TEXT};
use super::super::schemas::{reports, scalar_kind};
use super::super::types::{DecodeOutcome, Decoding, Opened, TableReadPhase, TokenPart};
use super::super::types::{ParsedEvents, TomlText};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{DecodeBuffer, DecodedSlice, DigitBuffer, HeldSpace};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{ByteSlice, Trees};
use ryo_language::{Count, Offset};
use std::fmt::{Debug, Display, Formatter, Write as _};
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::parser::parse_document;
use toml_parser::{ParseError, Raw, Source, Span};

/// A tree the writer writes the parser's events into. Every byte before its end is in one token: the text no event spans is
/// written as text the parser could not read before the next event.
pub(in super::super) trait TreeSink {
    /// Where the last token written ends.
    fn end(&self) -> Offset;
    /// Opens a node of `kind` at `at`, after the gap before it, or where the last token ends when the event starts before it.
    fn enter(&mut self, kind: Kind, at: Offset);
    /// Closes the innermost node open where the last token ends.
    fn leave(&mut self);
    /// Writes a token of `kind` from `start` to `end`, after the gap before it.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset);
    /// Writes the text no event spans up to `length`, and closes the document.
    fn finish(&mut self, length: Offset);
    /// Writes a token as `token` does, with the text its library decoded from it.
    fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: DecodedSlice<'_>);
}

/// Displays a finite `f64` using its shortest decimal round-trip representation (identical to `Debug`).
struct FloatDisplay(f64);

impl Display for FloatDisplay {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(&self.0, f)
    }
}

/// The offset of a byte index of the text.
pub(in super::super) fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Where a span of the parser starts.
pub(in super::super) fn start_of(span: Span) -> Offset {
    offset(Count::from(span.start()))
}

/// Where a span of the parser ends.
pub(in super::super) fn end_of(span: Span) -> Offset {
    offset(Count::from(span.end()))
}

/// The receiver of the parser's events: it writes them into the file tree as nodes and tokens.
pub(in super::super) struct EventWriter<'s, 'b, T: TreeSink> {
    /// The tree, and where its last token ends.
    pub(in super::super) tree: T,
    /// The text parsed, which an unquoted scalar's bytes are read from to decode it.
    pub(in super::super) source: Source<'s>,
    /// The constructs open, the document first.
    pub(in super::super) open: &'b mut Vec<Kind>,
    /// White space and text the parser could not read, met after a part of a key.
    pub(in super::super) held: &'b mut Vec<HeldSpace>,
    /// Whether a header is being read, so a key opens no key-value.
    pub(in super::super) reading: TableReadPhase,
    /// An empty token that waits for the next one.
    pub(in super::super) empty: Option<HeldSpace>,
    /// How many arrays and inline tables are open.
    pub(in super::super) depth: Count,
    /// How many the parser was told not to open, whose closing it still gives.
    pub(in super::super) refused: Count,
    /// The text the decoder writes into, reused across files.
    pub(in super::super) decode_buf: &'b mut DecodeBuffer,
    /// Reusable buffer for formatting scalar digits without separators.
    pub(in super::super) digit_buf: &'b mut DigitBuffer,
    /// What the library's decoder refused, which its recoverable parse leaves to the value's reader.
    pub(in super::super) refusals: Vec<ParseError>,
}

impl<T: TreeSink> EventWriter<'_, '_, T> {
    /// The kind of the innermost construct open: the document when none other is.
    pub(in super::super) fn top(&self) -> Kind {
        self.open.last().copied().unwrap_or(Kind::Node(Node::Toml))
    }

    /// Opens a construct at `at`, after any text before it the parser gave no event for: that text is not the construct's.
    pub(in super::super) fn enter(&mut self, kind: Kind, at: Offset) {
        self.tree.enter(kind, at);
        self.open.push(kind);
    }

    /// Closes the innermost construct open, after the tokens it holds; the document stays open.
    pub(in super::super) fn leave(&mut self) {
        self.flush();
        if self.open.len() > 1 {
            let _: Option<Kind> = self.open.pop();
            self.tree.leave();
        }
    }

    /// Writes a token of `kind` over `span`.
    pub(in super::super) fn token(&mut self, kind: Kind, span: Span) {
        self.write(HeldSpace {
            kind,
            start: start_of(span),
            end: end_of(span),
        });
    }

    /// Writes a token. The parser stands in for what is missing (a closing bracket) with an empty token where it noticed, and may
    /// give the text it could not read there afterwards: an empty token waits for the next one, so the tokens are written in the
    /// order of the file.
    pub(in super::super) fn write(&mut self, token: HeldSpace) {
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
    pub(in super::super) fn flush(&mut self) {
        if let Some(mut empty) = self.empty.take() {
            empty.start = empty.start.max(self.tree.end());
            empty.end = empty.start;
            self.put(empty);
        }
    }

    /// Writes a token, and before it any text the parser gave no event for.
    pub(in super::super) fn put(&mut self, token: HeldSpace) {
        self.tree.token(token.kind, token.start, token.end);
    }

    /// Writes the white space and comments held after a part of a key.
    pub(in super::super) fn release(&mut self) {
        let count = self.held.len();
        for index in 0..count {
            if let Some(each) = self.held.get(index).copied() {
                self.write(each);
            }
        }
        self.held.clear();
    }

    /// Closes the key, and the key-value it is in, when the line or the entry ends before its value.
    pub(in super::super) fn close_entry(&mut self) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave();
            self.release();
        }
        if self.top() == Kind::Node(Node::Keyval) {
            self.leave();
        }
    }

    /// Closes everything below the document.
    pub(in super::super) fn close_all(&mut self) {
        self.release();
        while self.open.len() > 1 {
            self.leave();
        }
    }

    /// Closes the key-value whose value has just ended.
    pub(in super::super) fn value_ended(&mut self) {
        if self.top() == Kind::Node(Node::Keyval) {
            self.leave();
        }
    }

    /// Writes white space or text the parser could not read, or holds it when it comes after a part of a key, whose key may go on.
    pub(in super::super) fn trivia(&mut self, kind: Kind, span: Span) {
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
    pub(in super::super) fn header(&mut self, kind: Kind, bracket: Kind, span: Span) {
        self.close_all();
        self.enter(kind, start_of(span));
        self.token(bracket, span);
        self.reading = TableReadPhase::Header;
    }

    /// Writes the bracket of `kind` that ends a header, after closing its key.
    pub(in super::super) fn header_closed(&mut self, kind: Kind, span: Span) {
        if self.top() == Kind::Node(Node::Key) {
            self.leave();
        }
        self.release();
        self.token(kind, span);
        self.reading = TableReadPhase::Entries;
    }

    /// Opens an array or an inline table, or, past the nesting the library reads, writes its opening as text the parser could not
    /// read and tells the parser to stop.
    pub(in super::super) fn nest(&mut self, kind: Kind, bracket: Kind, span: Span) -> Opened {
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
    pub(in super::super) fn unnest(&mut self, kind: Kind, bracket: Kind, span: Span) {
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
    pub(in super::super) fn decode(
        &mut self,
        span: Span,
        encoding: Option<Encoding>,
        part: TokenPart,
    ) -> Decoding {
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
    pub(in super::super) fn decoded(&mut self, kind: Kind, span: Span, said: DecodeOutcome) {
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
    pub(in super::super) fn scalar_value(
        &mut self,
        classified: ScalarKind,
        span: Span,
        said: DecodeOutcome,
    ) {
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

/// One document's output and the parser dependencies borrowed from the provider.
pub(in super::super) struct DocumentParser<'p, I, U, T> {
    /// The linked kit for the event pass.
    instruments: &'p I,
    /// Source prefix reader chosen for the provider.
    source: &'p U,
    /// The output for this document, with its document node open.
    tree: T,
}

impl<'p, I: ryo_language::Instruments, U: Trees, T: TreeSink> DocumentParser<'p, I, U, T> {
    /// Bind the file writer before processing any parser events.
    pub(in super::super) const fn new(instruments: &'p I, source: &'p U, tree: T) -> Self {
        Self {
            instruments,
            source,
            tree,
        }
    }
}

/// Drive the event writer for a complete TOML source.
pub(in super::super) trait ParseEvents {
    /// The completed tree returned alongside diagnostics.
    type Tree: TreeSink;
    /// Fill and close the bound document tree.
    fn parse_events(
        self,
        text: SyntaxSource<'_>,
        writer_open: &mut Vec<Kind>,
        held: &mut Vec<HeldSpace>,
        decode_buf: &mut DecodeBuffer,
        digit_buf: &mut DigitBuffer,
    ) -> ParsedEvents<Self::Tree>;
}

impl<I: ryo_language::Instruments, U: Trees, T: TreeSink> ParseEvents
    for DocumentParser<'_, I, U, T>
{
    type Tree = T;
    fn parse_events(
        self,
        text: SyntaxSource<'_>,
        writer_open: &mut Vec<Kind>,
        held: &mut Vec<HeldSpace>,
        decode_buf: &mut DecodeBuffer,
        digit_buf: &mut DigitBuffer,
    ) -> ParsedEvents<T> {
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
            tree: self.tree,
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
            tree: writer.tree,
            readable: Count::from(content.0.len()),
            reports,
        };
        self.instruments.leave(mark, &[]);
        parsed
    }
}
