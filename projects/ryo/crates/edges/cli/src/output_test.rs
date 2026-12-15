//! Proves how a command's answer is printed in each format, and each error with its next step.
use super::progress::ProgressSlot;
use super::render::factory as render_factory;
use super::render::interface::Encoded;
use super::render::types::{Destination, Document, Format, Held};
use super::{FormatSwitch, PresentationServicePort as _, unwritten};
use crate::outcome::Outcome;
use crate::output::render::interface::Render as _;
use crate::output::render::types::Destination as RenderDestination;
use instrumentation::Off;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::io::{Error as IoError, ErrorKind, Result as IoResult, Write};
use std::panic::Location;

/// An answer of one line of text, as a command's `schemas.rs` would write it.
struct Line(&'static str);

impl Display for Line {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0)
    }
}

impl Encoded for Line {
    fn json(&self, to: &mut impl Write) -> IoResult<()> {
        serde_json::to_writer(to, self.0).map_err(IoError::from)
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
        ProgressSlot::default(),
        RenderDestination::Console,
        Off,
    );
    assert_eq!(
        quiet.present(&Line("an answer"), Outcome::Success),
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
        ProgressSlot::default(),
        Destination::Captured(output.clone()),
        Off,
    );
    markdown
        .answer(&Line("\x1b[1mbold\x1b[0m text"))
        .expect("markdown");
    assert_eq!(output.take(), b"bold text");

    // The capture stream strips styles too. A zero-capacity raw sink rejects
    // even one escape byte if the adapter passes styles through.
    let full = render_factory::render(
        Format::Markdown,
        ProgressSlot::default(),
        Destination::Full,
        Off,
    );
    full.answer(&Line("\x1b[1m\x1b[0m"))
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

/// A stream whose every write ends in `kind`: a reader that closed, or a disk that is full.
struct Refusing(ErrorKind);

impl Write for Refusing {
    fn write(&mut self, _buf: &[u8]) -> IoResult<usize> {
        Err(IoError::from(self.0))
    }

    fn flush(&mut self) -> IoResult<()> {
        Err(IoError::from(self.0))
    }
}

/// Writes a whole JSON answer onto a stream that refuses every write with `kind`.
fn json_onto_refusing(kind: ErrorKind) -> Result<(), ErrorKind> {
    let json = render_factory::render(
        Format::Json,
        ProgressSlot::default(),
        RenderDestination::Console,
        Off,
    );
    super::written(
        json.document(),
        Refusing(kind),
        |mut held| Write::write_all(&mut held, b"{}").map_err(|error| error.kind()),
        IoError::kind,
    )
}

/// A JSON answer is held until the run ends well, so the refusal of the stream is the one that comes out.
#[test]
fn written_hands_on_the_refusal_of_a_closed_stream() {
    assert_eq!(
        json_onto_refusing(ErrorKind::BrokenPipe),
        Err(ErrorKind::BrokenPipe),
        "BrokenPipe surfaces from final flush"
    );
}

/// A write that fails for any other reason is handed on as that reason.
#[test]
fn written_hands_on_the_refusal_of_a_full_disk() {
    assert_eq!(
        json_onto_refusing(ErrorKind::StorageFull),
        Err(ErrorKind::StorageFull),
        "StorageFull surfaces from final write"
    );
}

/// A run that stops leaves the stream without a prefix of a document: `body`'s failure comes out and nothing was written.
#[test]
fn written_leaves_nothing_when_the_body_stops() {
    let json = render_factory::render(
        Format::Json,
        ProgressSlot::default(),
        RenderDestination::Console,
        Off,
    );
    let outcome: Result<(), &str> = super::written(
        json.document(),
        Refusing(ErrorKind::StorageFull),
        |_held| Err("stopped"),
        |_error| "unwritten",
    );
    assert_eq!(
        outcome,
        Err("stopped"),
        "failing body never flushes partial JSON to stream"
    );
}

/// A failed encoder leaves only direct line output visible to the caller.
#[test]
fn partial_output_obeys_the_selected_framing() {
    for (document, expected) in [(Document::Whole, ""), (Document::Lines, "partial")] {
        let mut bytes = Vec::new();
        let result = super::written(
            document,
            &mut bytes,
            |mut frame| {
                frame.write_all(b"partial").expect("write prefix");
                frame.flush().expect("flush prefix");
                Err("stopped")
            },
            |_| "unwritten",
        );
        assert_eq!(result, Err("stopped"));
        assert_eq!(bytes, expected.as_bytes(), "{document:?}");
    }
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
            ProgressSlot::default(),
            Destination::Captured(dest.clone()),
            Off,
        );
        render.answer(&Line("value")).expect("answer");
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
        ProgressSlot::default(),
        Destination::Captured(dest.clone()),
        Off,
    );
    render.answer(&Line("\x1b[1mvalue\x1b[0m")).expect("answer");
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
