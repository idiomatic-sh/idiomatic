//! Shared behavior of a concrete renderer and the implementation selected by the CLI factory.
use super::factory;
use super::interface::RenderOutboundPort;
use super::types::{AnswerForm, DestinationService, Document, EncodedAnswer, Format, Held};
use crate::output::PresentationServicePort as _;
use crate::output::progress::{ProgressMode, ProgressService};
use instrumentation::recording::Recorder;
use std::cell::Cell;
use std::io::{Error as IoError, ErrorKind, Result as IoResult, Write as _};

/// A test composition root with independent output, progress and recording state.
#[derive(Default)]
pub(super) struct Invocation {
    pub(super) kit: Recorder,
    pub(super) slot: ProgressService,
    output: Held,
}

impl Invocation {
    pub(super) fn destination(&self) -> DestinationService {
        DestinationService::Captured(self.output.clone())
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
struct AnswerWriter {
    displayed: Cell<usize>,
    encoded: Cell<usize>,
}

impl AnswerWriter {
    fn encode(&self, form: AnswerForm) -> EncodedAnswer {
        match form {
            AnswerForm::Text => {
                self.displayed.set(self.displayed.get() + 1);
                EncodedAnswer::Text("\x1b[1mfirst\x1b[0m\nsecond".to_owned())
            }
            AnswerForm::Json => {
                self.encoded.set(self.encoded.get() + 1);
                EncodedAnswer::Json("42".to_owned())
            }
            AnswerForm::None => EncodedAnswer::None,
        }
    }
}

fn refused_answer(form: AnswerForm) -> IoResult<EncodedAnswer> {
    match form {
        AnswerForm::Text => Ok(EncodedAnswer::Text("text only".to_owned())),
        AnswerForm::Json => Err(IoError::new(ErrorKind::InvalidData, "not encodable")),
        AnswerForm::None => Ok(EncodedAnswer::None),
    }
}

/// One renderer with the invocation it was composed for and the requested output policy.
pub(super) struct RenderContractCase<R> {
    pub(super) renderer: R,
    pub(super) format: Format,
    pub(super) run: Invocation,
}

impl<R> RenderContractCase<R>
where
    R: RenderOutboundPort,
{
    fn exercise(&self) {
        let subject = &self.renderer;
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
        match subject.progress_mode() {
            ProgressMode::Silent => assert_eq!(format, Format::Quiet),
            ProgressMode::Drawn => {
                assert_ne!(format, Format::Quiet);
                run.slot.mark_active();
                subject.settle();
                run.slot.assert_no_bar();
            }
        }
        subject.settle();
        run.slot.assert_no_bar();

        let answer = AnswerWriter::default();
        subject
            .write_answer(Ok(answer.encode(subject.answer_form())))
            .expect("render answer");
        assert_eq!(answer.displayed.get(), text);
        assert_eq!(answer.encoded.get(), encoded);
        assert_eq!(run.output.take(), bytes.as_bytes());
        run.assert_calls(format, 1);

        let mut opened = subject.open_stream().expect("open destination");
        let out = opened.stream().expect("even quiet must supply a stream");

        out.write_all(b"\x1b[1ma\x1b[0m\n").expect("first row");
        out.write_all(b"b").expect("second row");
        out.flush().expect("flush stream");
        opened.finish().expect("close stream");
        assert_eq!(run.output.take(), stream.as_bytes());

        let result = subject.write_answer(refused_answer(subject.answer_form()));
        if format == Format::Json {
            let error = result.expect_err("JSON refusal must reach the caller");
            assert_eq!(error.kind(), ErrorKind::InvalidData);
            assert_eq!(error.to_string(), "not encodable");
        } else {
            result.expect("no JSON required");
        }
        assert_eq!(run.output.take(), fallback.as_bytes());
        run.assert_calls(format, 2);
    }

    /// Require matching behavior through both the typed implementation and production dispatch.
    pub(super) fn check(&self) {
        self.exercise();
        let format = self.format;
        let selected = Invocation::default();
        let routed = factory::render(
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
        let refusing = factory::render(
            format,
            full.slot.clone(),
            DestinationService::Full,
            full.kit.clone(),
        );
        let expected = if format == Format::Quiet {
            Ok(())
        } else {
            Err(ErrorKind::WriteZero)
        };
        let answer = refusing.answer(Ok(AnswerWriter::default().encode(refusing.answer_form())));
        assert_eq!(answer.map_err(|error| error.kind()), expected);
        let mut opened = refusing
            .open_stream()
            .expect("opening a full destination still succeeds");
        let out = opened
            .stream()
            .expect("a full destination still has a stream");
        let streamed = out.write_all(b"row").map_err(|error| error.kind());
        assert_eq!(streamed, expected);
        opened.finish().expect("close stream");
        full.assert_calls(format, 1);
        ryo_replay::report::contract_subject(
            std::any::type_name_of_val(&Self::check),
            &self.renderer,
        );
    }
}

/// These formats have identical redirected bytes. A swapped factory branch still has to fail.
#[test]
#[should_panic(expected = "wrong render point")]
fn rejects_terminal_in_place_of_markdown() {
    let run = Invocation::default();
    let terminal = factory::render(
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
