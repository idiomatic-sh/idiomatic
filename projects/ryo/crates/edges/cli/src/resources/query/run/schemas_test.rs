//! What the schemas of this command accept and refuse, one row of `CASES` for each input.
use super::super::interface::RunArguments;
use super::RunSchemaError;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Selection, Word};
use crate::output::progress::ProgressSlot;
use crate::output::render::factory as render_factory;
use crate::output::render::interface::Render as _;
use crate::output::render::types::{Destination, Format};
use clap::Parser;
use instrumentation::Off;
use std::io::{Error as IoError, ErrorKind, Result as IoResult, Write};

/// What a row gives the schemas: a command line, as clap reads it, or the error a stream refuses
/// every write of the JSON answer with.
#[derive(Debug)]
enum Given {
    /// The command line, one argument at a time.
    Line(Vec<&'static str>),
    /// What the stream the JSON answer is written to refuses each write with.
    Stream(ErrorKind),
}

/// What the schemas answer.
#[derive(Debug, PartialEq, Eq)]
enum Answered {
    /// Of a command line: row limit and number of queries.
    Request(usize, usize),
    /// Of a stream: the run ended with no error.
    Delivered,
}

/// What a row gives the schemas.
type Input = Given;
/// What the schemas answer.
type Value = Answered;
/// Why the schemas refused or failed.
type Failure = RunSchemaError;

/// Reads a command line into this command's arguments.
#[derive(clap::Parser)]
struct Line {
    /// Where the command line looks for the project, which the command tree reads into the edge.
    #[arg(long)]
    root: Option<String>,
    /// Flattened `query run` arguments.
    #[command(flatten)]
    arguments: RunArguments,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("arguments_become_a_request"),
        word: Word::Succeeds,
        input: || Given::Line(vec!["--text", "x"]),
        expect: Expect::Value(Answered::Request(20_usize, 1_usize)),
    },
    Case {
        name: CaseName("the_limit_is_the_one_the_line_gives"),
        word: Word::Succeeds,
        input: || Given::Line(vec!["--text", "x", "--limit", "5"]),
        expect: Expect::Value(Answered::Request(5_usize, 1_usize)),
    },
    Case {
        name: CaseName("each_text_is_a_rule_named_by_its_place"),
        word: Word::Succeeds,
        input: || Given::Line(vec!["--text", "x", "--text", "y"]),
        expect: Expect::Value(Answered::Request(20_usize, 2_usize)),
    },
    Case {
        name: CaseName("a_blank_value_is_refused"),
        word: Word::Refuses,
        input: || Given::Line(vec!["--text", " "]),
        expect: Expect::Error(RunSchemaError::BlankText),
    },
    Case {
        name: CaseName("a_blank_value_among_several_is_refused"),
        word: Word::Refuses,
        input: || Given::Line(vec!["--text", "x", "--text", " "]),
        expect: Expect::Error(RunSchemaError::BlankText),
    },
    Case {
        name: CaseName("a_closed_stream_ends_the_json_answer_as_closed"),
        word: Word::Succeeds,
        input: || Given::Stream(ErrorKind::BrokenPipe),
        expect: Expect::Value(Answered::Delivered),
    },
    Case {
        name: CaseName("fails_when_the_disk_fails_saying_why"),
        word: Word::Fails,
        input: || Given::Stream(ErrorKind::StorageFull),
        expect: Expect::Refusal(|error| match error {
            RunSchemaError::Output(reason) if !reason.is_empty() => Selection::Matches,
            RunSchemaError::BlankText
            | RunSchemaError::Failed(_)
            | RunSchemaError::OutputClosed
            | RunSchemaError::Output(_) => Selection::Differs,
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Given::Line(line) => requested(line),
        Given::Stream(kind) => json_ended_by(kind).map(|()| Answered::Delivered),
    }
}

/// Reads a command line into the request the schemas build of it.
fn requested(line: Vec<&'static str>) -> Result<Value, Failure> {
    let parsed = <Line as Parser>::try_parse_from(std::iter::once("ryo").chain(line))
        .expect("the row's command line is well formed");
    parsed
        .arguments
        .select()
        .input
        .checked(parsed.root.unwrap_or_else(|| ".".to_owned()))
        .map(|request| {
            let limit = usize::from(request.limit);
            let named = request.queries.len();
            Answered::Request(limit, named)
        })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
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

/// How the run ends when its whole JSON answer is written onto a refusing stream.
fn json_ended_by(kind: ErrorKind) -> Result<(), RunSchemaError> {
    let json_render = render_factory::render(
        Format::Json,
        ProgressSlot::default(),
        Destination::Console,
        Off,
    );
    let ended = crate::output::written(
        json_render.document(),
        Refusing(kind),
        |mut held| Write::write_all(&mut held, b"{}").map_err(|error| super::unwritten(&error)),
        super::unwritten,
    );
    super::delivered(ended)
}
