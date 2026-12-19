//! Proves how a command's answer is printed in each format, and each error with its next step.
use super::progress::ProgressService;
use super::render::factory as render_factory;
use super::render::types::{
    AnswerForm, DestinationService, DestinationServicePort as _, Document, EncodedAnswer, Format,
    Held,
};
use super::{
    FormatSwitch, PresentationServicePort as _, ReportWriterServicePort as _, RowWriter, unwritten,
};
use crate::outcome::Outcome;
use crate::output::render::interface::RenderOutboundPort as _;
use instrumentation::Off;
use ryo_query::inbound::use_cases::query::types::RunReport;
use std::io::{ErrorKind, Write as _};
use std::panic::Location;

/// An answer of one line of text, as a command's `schemas.rs` would write it.
struct Line(&'static str);

impl Line {
    fn encode(&self, form: AnswerForm) -> EncodedAnswer {
        match form {
            AnswerForm::Text => EncodedAnswer::Text(self.0.to_owned()),
            AnswerForm::Json => EncodedAnswer::Json(format!("\"{}\"", self.0)),
            AnswerForm::None => EncodedAnswer::None,
        }
    }
}

/// A switch with the three flags a command line can give.
const fn switch(format: Format, json: bool, quiet: bool) -> FormatSwitch {
    FormatSwitch {
        format,
        json,
        quiet,
    }
}

/// Without a flag the format named by `--format` is the one chosen.
#[test]
fn format_succeeds_as_the_one_named() {
    assert_eq!(
        switch(Format::Markdown, false, false).format(),
        Format::Markdown,
        "explicit markdown format is preserved"
    );
    assert_eq!(
        switch(Format::Terminal, false, false).format(),
        Format::Terminal,
        "explicit terminal format is preserved"
    );
}

/// `--json` is `--format json`.
#[test]
fn json_succeeds_as_the_json_format() {
    assert_eq!(
        switch(Format::Terminal, true, false).format(),
        Format::Json,
        "--json selects Format::Json"
    );
}

/// `--quiet` wins over every other flag.
#[test]
fn quiet_succeeds_over_every_other_flag() {
    assert_eq!(
        switch(Format::Markdown, true, true).format(),
        Format::Quiet,
        "--quiet overrides --format and --json"
    );
}

/// A quiet answer prints nothing and preserves the outcome.
#[test]
fn print_succeeds_quietly() {
    let quiet = render_factory::render(
        Format::Quiet,
        ProgressService::default(),
        DestinationService::Console,
        Off,
    );
    assert_eq!(
        quiet.present(
            Ok(Line("an answer").encode(quiet.answer_form())),
            Outcome::Success,
        ),
        Outcome::Success,
        "quiet render returns the command outcome"
    );
}

/// Markdown is the answer's text with its styles dropped.
#[test]
fn markdown_succeeds_without_styles() {
    let output = Held::default();
    let markdown = render_factory::render(
        Format::Markdown,
        ProgressService::default(),
        DestinationService::Captured(output.clone()),
        Off,
    );
    markdown
        .answer(Ok(
            Line("\x1b[1mbold\x1b[0m text").encode(markdown.answer_form())
        ))
        .expect("markdown");
    assert_eq!(output.take(), b"bold text");

    // The capture stream strips styles too. A zero-capacity raw sink rejects
    // even one escape byte if the adapter passes styles through.
    let full = render_factory::render(
        Format::Markdown,
        ProgressService::default(),
        DestinationService::Full,
        Off,
    );
    full.answer(Ok(Line("\x1b[1m\x1b[0m").encode(full.answer_form())))
        .expect("no style bytes");
}

/// An answer stdout refused ends the command as an error.
#[test]
fn unwritten_refuses_as_an_error() {
    assert_eq!(
        unwritten(&std::io::Error::other("the disk is full")),
        Outcome::Error,
        "unwritten stdout failure maps to Outcome::Error"
    );
}

/// Writes a report with `document` framing onto a refusing stream and returns the error kind.
fn report_onto_refusing(
    document: Document,
    destination: &DestinationService,
) -> Result<(), ErrorKind> {
    let writer = RowWriter::new(ryo_relations::cells::factory::new(Off), document, Off);
    let mut stream = destination.stream();
    for chunk in writer.stream_report(&RunReport::default()) {
        let text = chunk.map_err(|error| error.kind())?;
        stream
            .write_all(text.as_bytes())
            .map_err(|error| error.kind())?;
    }
    stream.flush().map_err(|error| error.kind())
}

/// A JSON report is buffered until encoding succeeds, then surfaces a closed stream (`BrokenPipe`).
#[test]
fn written_hands_on_the_refusal_of_a_closed_stream() {
    assert_eq!(
        report_onto_refusing(
            Document::Whole,
            &DestinationService::Refusing(ErrorKind::BrokenPipe)
        ),
        Err(ErrorKind::BrokenPipe),
        "BrokenPipe surfaces from write"
    );
    assert_eq!(
        report_onto_refusing(
            Document::Whole,
            &DestinationService::RefusingFlush(ErrorKind::BrokenPipe)
        ),
        Err(ErrorKind::BrokenPipe),
        "BrokenPipe surfaces from final flush"
    );
}

/// A write or flush failure for any other reason surfaces with that exact error kind.
#[test]
fn written_hands_on_the_refusal_of_a_full_disk() {
    assert_eq!(
        report_onto_refusing(
            Document::Whole,
            &DestinationService::Refusing(ErrorKind::StorageFull)
        ),
        Err(ErrorKind::StorageFull),
        "StorageFull surfaces from JSON write"
    );
    assert_eq!(
        report_onto_refusing(
            Document::Lines,
            &DestinationService::RefusingFlush(ErrorKind::StorageFull)
        ),
        Err(ErrorKind::StorageFull),
        "StorageFull surfaces from streamed line flush"
    );
}

/// Markdown strips ANSI escapes from opened streams unconditionally via `plain_stream()`
/// (routing console destinations through `Output::PlainConsole`), even when the underlying
/// destination preserves ANSI on `stream()`.
#[test]
fn markdown_stream_strips_styles_unconditionally() {
    let styled_input = b"\x1b[1mheading\x1b[0m\n";

    // Control: Terminal on an ANSI-preserving destination keeps the escapes on `stream()`.
    let raw_dest = Held::default();
    let terminal = render_factory::render(
        Format::Terminal,
        ProgressService::default(),
        DestinationService::StyledCaptured(raw_dest.clone()),
        Off,
    );
    let mut opened_terminal = terminal.open_stream().expect("open terminal stream");
    let terminal_out = opened_terminal
        .stream()
        .expect("terminal supplies a stream");
    terminal_out
        .write_all(styled_input)
        .expect("write styled line to terminal");
    terminal_out.flush().expect("flush terminal stream");
    opened_terminal.finish().expect("close terminal stream");
    assert_eq!(
        raw_dest.take(),
        styled_input,
        "control destination preserves ANSI escapes when `stream()` is used"
    );

    // Subject: Markdown on the exact same ANSI-preserving destination strips escapes because
    // `RenderMarkdownAdapter::open_stream()` selects `plain_stream()`.
    let markdown_dest = Held::default();
    let markdown = render_factory::render(
        Format::Markdown,
        ProgressService::default(),
        DestinationService::StyledCaptured(markdown_dest.clone()),
        Off,
    );
    let mut opened = markdown.open_stream().expect("open markdown stream");
    let out = opened.stream().expect("markdown supplies a stream");
    out.write_all(styled_input)
        .expect("write styled line to markdown");
    out.flush().expect("flush markdown stream");
    opened.finish().expect("close markdown stream");
    assert_eq!(markdown_dest.take(), b"heading\n");

    // Console destination: Markdown opens `Output::PlainConsole` unconditionally.
    let console_markdown = render_factory::render(
        Format::Markdown,
        ProgressService::default(),
        DestinationService::Console,
        Off,
    );
    let mut console_opened = console_markdown
        .open_stream()
        .expect("open console markdown stream");
    let console_stream = console_opened
        .stream()
        .expect("console markdown supplies a stream");
    assert!(
        console_stream.is_plain_console(),
        "Markdown console stream must use Output::PlainConsole"
    );
    console_opened
        .finish()
        .expect("close console markdown stream");
}

/// A redirected command must never mix its answer with another invocation.
#[test]
fn redirected_answers_and_streams_use_the_injected_buffer() {
    for (format, expected) in [
        (Format::Terminal, "value-stream"),
        (Format::Markdown, "value-stream"),
        (Format::Json, "\"value\"\n-stream"),
        (Format::Quiet, ""),
    ] {
        let dest = Held::default();
        let render = render_factory::render(
            format,
            ProgressService::default(),
            DestinationService::Captured(dest.clone()),
            Off,
        );
        render
            .answer(Ok(Line("value").encode(render.answer_form())))
            .expect("answer");
        let mut opened = render.open_stream().expect("open destination");
        let out = opened.stream().expect("even quiet must supply a stream");

        out.write_all(b"-stream").expect("stream");
        out.flush().expect("flush stream");
        opened.finish().expect("close stream");
        assert_eq!(dest.take(), expected.as_bytes(), "{format:?}");
    }
}

/// A captured terminal has the same plain text as a redirected console.
#[test]
fn captured_terminal_strips_styles_from_answers_and_streams() {
    let dest = Held::default();
    let render = render_factory::render(
        Format::Terminal,
        ProgressService::default(),
        DestinationService::Captured(dest.clone()),
        Off,
    );
    render
        .answer(Ok(Line("\x1b[1mvalue\x1b[0m").encode(render.answer_form())))
        .expect("answer");
    let mut opened = render.open_stream().expect("open destination");
    let out = opened.stream().expect("even quiet must supply a stream");

    out.write_all(b"\x1b[").expect("start style");
    out.flush().expect("flush partial escape");
    out.write_all(b"1m-stream\x1b[0m").expect("stream");
    out.flush().expect("flush stream");
    opened.finish().expect("close stream");
    assert_eq!(dest.take(), b"value-stream");
}

/// A missing payload must leave a useful message with or without a source location.
#[test]
fn panic_details_preserve_location_and_identify_non_text_payloads() {
    let at = Location::caller();
    assert_eq!(
        super::panic_detail(Some(at), Some("bad input")),
        format!(" at {}:{}: bad input", at.file(), at.line()),
        "the original location and message are retained"
    );
    assert_eq!(
        super::panic_detail(None, None),
        ": panic with a non-text payload",
        "an opaque payload still explains the internal error"
    );
}
