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

use super::constants::NOT_UTF8;
use super::schemas::{event_kind, reports, string_kind};
use super::types::{Decoding, Opened, ParsedEvents, TableReadPhase, TokenPart, TomlText};
use super::walk::service::Numbered;
use super::writer::service::{EventWriter, TreeSink, offset, start_of};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{
    DecodeBuffer, Decodings, DigitBuffer, HeldSpace, ParserScratch,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    ByteSlice, Count, FileTreeWriter, NameText, Offset, SyntaxAcceptance, TreeWrite as _,
    Trees as _, TreesService, WalkError,
};
use toml_parser::decoder::Encoding;
use toml_parser::parser::{EventKind, EventReceiver, parse_document};
use toml_parser::{ErrorSink, ParseError, Source, Span};

/// The `toml_parser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxTomlParserAdapter<I> {
    /// The instrument kit supplied by the language composition root.
    pub(crate) instruments: I,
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

/// Reads the events of `text` into `tree`, which already holds the document node, and closes the document.
pub(super) fn parse_events<T>(
    tree: T,
    text: SyntaxSource<'_>,
    writer_open: &mut Vec<Kind>,
    held: &mut Vec<HeldSpace>,
    decode_buf: &mut DecodeBuffer,
    digit_buf: &mut DigitBuffer,
) -> ParsedEvents<T>
where
    T: TreeSink,
{
    // TOML is UTF-8: the library reads the text up to the first byte that is not, and the rest is text it could not read.
    let readable_text = TreesService.readable_text(ByteSlice::from(text.0));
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
    ParsedEvents {
        tree: writer.tree,
        readable: Count::from(content.0.len()),
        reports,
    }
}

impl<I: ryo_language::Instruments> SyntaxPort for SyntaxTomlParserAdapter<I> {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_>,
    ) -> Result<(), WalkError> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxTomlParserAdapter.read)
            )));
        let length = offset(Count::from(text.0.len()));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Toml)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        let ParsedEvents {
            tree,
            readable,
            reports,
        } = parse_events(
            Numbered::new(builder, decodings, &mut scratch.numbered_open),
            text,
            &mut scratch.writer_open,
            &mut scratch.held,
            &mut scratch.decode_buf,
            &mut scratch.digit_buf,
        );
        let tree_writer = tree.builder;
        let accepted = reports.is_empty() && usize::from(readable) == text.0.len();
        if usize::from(readable) < text.0.len() {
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
        Ok(())
    }
}
