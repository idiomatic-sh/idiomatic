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

use super::schemas::{event_kind, string_kind};
use super::types::{Decoding, Opened, TableReadPhase, TokenPart, TomlPasses};
use super::walk::service::{PublishDiagnostics as _, TomlTokenWriter};
use super::writer::service::{DocumentParser, EventWriter, ParseEvents as _, TreeSink, start_of};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{Decodings, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{Count, FileTreeWriter, Offset, TreeWrite as _, WalkError};
use toml_parser::decoder::Encoding;
use toml_parser::parser::{EventKind, EventReceiver};
use toml_parser::{ErrorSink, Span};

/// The `toml_parser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxTomlParserAdapter<I, R, U> {
    /// Retains decoded tokens for the relation readers.
    pub(crate) recorder: R,
    /// Parser passes bound to the provider's source reader and measuring kit.
    pub(crate) passes: TomlPasses<I, U>,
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

impl<
    I: ryo_language::Instruments,
    R: crate::domain::file_view::interface::FileView + Send + Sync,
    U: ryo_language::Trees + Send + Sync,
> SyntaxPort<I> for SyntaxTomlParserAdapter<I, R, U>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) -> Result<(), WalkError> {
        let mark = self
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxTomlParserAdapter.read)
            )));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Toml)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        let tree = TomlTokenWriter::new(
            &self.recorder,
            builder,
            decodings,
            &mut scratch.numbered_open,
        );
        let parser = DocumentParser::new(&self.passes.instruments, &self.passes.source, tree);
        let parsed = parser.parse_events(
            text,
            &mut scratch.writer_open,
            &mut scratch.held,
            &mut scratch.decode_buf,
            &mut scratch.digit_buf,
        );
        self.passes.publish(parsed, Count::from(text.0.len()));
        self.passes.instruments.leave(mark, &[]);
        Ok(())
    }
}
