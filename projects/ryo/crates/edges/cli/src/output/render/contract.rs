//! Shared behavior of a concrete renderer and the implementation selected by the CLI factory.

use std::cell::Cell;
use std::io::{self, Write as _};

use super::factory::render;
use super::interface::{Encoded, Render};
use super::types::{Destination, Document, Format, Held};
use crate::output::progress::{ProgressShown, ProgressSlot};
use instrumentation::recording::Recorder;

/// A test composition root with independent output, progress and recording state.
#[derive(Default)]
pub(super) struct Invocation {
    pub(super) kit: Recorder,
    pub(super) slot: ProgressSlot,
    output: Held,
}

impl Invocation {
    pub(super) fn destination(&self) -> Destination {
        Destination::Captured(self.output.clone())
    }

    fn assert_calls(&self, format: Format, expected: u64) {
        let point = match format {
            Format::Json => "cli.render.json",
            Format::Terminal => "cli.render.terminal",
            Format::Markdown => "cli.render.markdown",
            Format::Quiet => "cli.render.quiet",
        };
        let snapshot = self
            .kit
            .snapshot()
            .expect("balanced render instrumentation");
        assert_eq!(snapshot.threads.len(), 1);
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(points.len(), 1);
        assert_eq!(
            points.get(point).map(|sample| sample.calls),
            Some(expected),
            "wrong render point"
        );
    }
}

/// Count both encoding paths, including work whose result the renderer discards.
#[derive(Default)]
struct Answer {
    displayed: Cell<usize>,
    encoded: Cell<usize>,
}

impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.displayed.set(self.displayed.get() + 1);
        f.write_str("\x1b[1mfirst\x1b[0m\nsecond")
    }
}

impl Encoded for Answer {
    fn json(&self, to: &mut dyn io::Write) -> io::Result<()> {
        self.encoded.set(self.encoded.get() + 1);
        to.write_all(b"42")
    }
}

struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("text only")
    }
}

impl Encoded for Refused {
    fn json(&self, to: &mut dyn io::Write) -> io::Result<()> {
        to.flush()?;
        Err(io::Error::new(io::ErrorKind::InvalidData, "not encodable"))
    }
}

/// One renderer with the invocation it was composed for and the requested output policy.
pub(super) struct RenderContractCase<R: ?Sized> {
    pub(super) renderer: Box<R>,
    pub(super) format: Format,
    pub(super) run: Invocation,
}

impl<R> RenderContractCase<R>
where
    R: Render + ?Sized,
{
    fn exercise(&self) {
        let subject = self.renderer.as_ref();
        let format = self.format;
        let run = &self.run;
        let (document, text, encoded, bytes, stream, fallback) = match format {
            Format::Json => (Document::Whole, 0, 1, "42\n", "a\nb", ""),
            Format::Markdown | Format::Terminal => {
                (Document::Lines, 1, 0, "first\nsecond", "a\nb", "text only")
            }
            Format::Quiet => (Document::Lines, 0, 0, "", "", ""),
        };
        assert_eq!(subject.document(), document);
        run.slot.mark_active();
        match subject.progress_shown() {
            ProgressShown::Silent => assert_eq!(format, Format::Quiet),
            ProgressShown::Drawn(slot) => {
                assert_ne!(format, Format::Quiet);
                slot.mark_active();
                subject.settle();
                slot.assert_no_bar();
            }
        }
        subject.settle();
        run.slot.assert_no_bar();

        let answer = Answer::default();
        let writer = subject.answer_writer();
        assert_eq!(writer.is_none(), format == Format::Quiet);
        if let Some(writer) = writer {
            writer.write_answer(&answer).expect("render answer");
        }
        assert_eq!(answer.displayed.get(), text);
        assert_eq!(answer.encoded.get(), encoded);
        assert_eq!(run.output.take(), bytes.as_bytes());
        run.assert_calls(format, 1);

        let mut called = false;
        subject
            .write_with(Box::new(|mut out| {
                called = true;
                out.write_all(b"\x1b[1ma\x1b[0m\n").expect("first row");
                out.write_all(b"b").expect("second row");
                out.flush().expect("flush stream");
            }))
            .expect("open stream");
        assert!(called, "even quiet must execute the streaming body");
        assert_eq!(run.output.take(), stream.as_bytes());

        let result = subject
            .answer_writer()
            .map_or(Ok(()), |sink| sink.write_answer(&Refused));
        if format == Format::Json {
            let error = result.expect_err("JSON refusal must reach the caller");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert_eq!(error.to_string(), "not encodable");
        } else {
            result.expect("no JSON required");
        }
        assert_eq!(run.output.take(), fallback.as_bytes());
        run.assert_calls(format, 2);
    }
}

impl<R> RenderContractCase<R>
where
    R: Render,
{
    /// Require matching behavior through both the typed implementation and production dispatch.
    pub(super) fn check(&self) {
        self.exercise();
        let format = self.format;
        let selected = Invocation::default();
        let routed = render(
            format,
            selected.slot.clone(),
            selected.destination(),
            selected.kit.clone(),
        );
        RenderContractCase {
            renderer: routed,
            format,
            run: selected,
        }
        .exercise();

        let full = Invocation::default();
        let refusing = render(
            format,
            full.slot.clone(),
            Destination::Full,
            full.kit.clone(),
        );
        let expected = if format == Format::Quiet {
            Ok(())
        } else {
            Err(io::ErrorKind::WriteZero)
        };
        let answer = refusing.answer(&Answer::default());
        assert_eq!(answer.map_err(|error| error.kind()), expected);
        // The callback owns stream writes. Only the callback receives a refused write.
        let mut streamed = None;
        refusing
            .write_with(Box::new(|mut out| {
                streamed = Some(out.write_all(b"row").map_err(|error| error.kind()));
            }))
            .expect("opening a full destination still succeeds");
        assert_eq!(streamed, Some(expected));
        full.assert_calls(format, 1);
        ryo_replay::report::contract_subject(
            std::any::type_name_of_val(&Self::check),
            self.renderer.as_ref(),
        );
    }
}

/// These formats have identical redirected bytes. A swapped factory branch still has to fail.
#[test]
#[should_panic(expected = "wrong render point")]
fn rejects_terminal_in_place_of_markdown() {
    let run = Invocation::default();
    let terminal = render(
        Format::Terminal,
        run.slot.clone(),
        run.destination(),
        run.kit.clone(),
    );
    RenderContractCase {
        renderer: terminal,
        format: Format::Markdown,
        run,
    }
    .exercise();
}
