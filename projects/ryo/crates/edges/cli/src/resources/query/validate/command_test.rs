//! What `query validate` promises its caller, one row of `CASES` for each case it has.

use instrumentation::recording::Recorder;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::RootPath;
use ryo_query::WorkerCount;

use super::command::ValidateArguments;
use super::composition::build;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::edge::Edge;
use crate::languages::LanguageRegistry;
use crate::outcome::Outcome;
use crate::output::progress::ProgressSlot;
use crate::output::render::factory::render;
use crate::output::render::types::Format;

/// The command line or a check of the selected grammar.
enum CaseInput {
    /// Run the parsed command line.
    Line(Vec<&'static str>),
    /// Verify both grammar paths report to the command recorder.
    Grammar,
}
/// Row input for the command case table.
type Input = CaseInput;
/// How many lines the command prints when it succeeds.
type Value = usize;
/// How the command ends when it does not succeed.
type Failure = Outcome;

/// Valid single-relation function query.
const VALID: &str =
    "let functions = select * from \"function\"; emit functions subject \"file\" key(\"span\");";
/// Misspelled keyword query.
const MISSPELLED: &str =
    "let functions = selekt * from \"function\"; emit functions subject \"file\" key(\"span\");";
/// Comparison against a kind no linked language declares.
const MISTYPED_KIND: &str = "let nodes = select * from \"syntax-tree\" where kind = \"functoin\"; emit nodes subject \"file\" key(\"span\");";
/// Query naming an undeclared host relation.
const HOSTED: &str =
    "let placed = select * from \"host.placed\"; emit placed subject \"path\" key(\"spec\");";

/// Reads a command line into this command's arguments.
#[derive(clap::Parser)]
struct Line {
    /// The arguments the line parses into.
    #[command(flatten)]
    arguments: ValidateArguments,
}

/// The rows of this command's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_command_recorder_reaches_root_and_module_grammar_stages"),
        word: Word::Succeeds,
        input: || Input::Grammar,
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("prints_ok_for_valid_text"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--text", VALID]),
        expect: Expect::Value(3_usize),
    },
    Case {
        name: CaseName("prints_the_error_with_its_span"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--text", MISSPELLED]),
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("a_kind_no_linked_language_has_is_refused"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--text", MISTYPED_KIND]),
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("a_relation_only_a_host_declares_is_refused"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--text", HOSTED]),
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("a_blank_text_is_refused"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--text", " "]),
        expect: Expect::Error(Outcome::Failure),
    },
];

/// Runs `query validate` on one command line and returns its line count or error outcome.
fn subject(input: Input) -> Result<Value, Failure> {
    let Input::Line(line) = input else {
        crate::cases::check_grammar(super::composition::build_syntax);
        return Ok(0);
    };
    let parsed = <Line as clap::Parser>::try_parse_from(std::iter::once("ryo").chain(line))
        .map_err(|_refused| Outcome::Error)?;
    let kit = Recorder::default();
    let quiet = render(
        Format::Quiet,
        ProgressSlot::default(),
        crate::output::render::types::Destination::Console,
        kit.clone(),
    );
    let registered = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("all nine languages link");
    let edge = Edge::new(
        RootPath::from(".".to_owned()),
        WorkerCount::from(1_u32),
        registered,
        quiet,
    );
    let command = build(&edge);
    let expected = u64::from(!parsed.arguments.text.trim().is_empty());
    let answer = command.answer(parsed.arguments);
    let snapshot = kit.snapshot().expect("balanced validation");
    let declarations = snapshot
        .threads
        .get(&std::thread::current().id())
        .and_then(|worker| worker.points.get("validate.declarations"))
        .map_or(0, |point| point.calls);
    assert_eq!(declarations, expected);
    answer.map(|verdict| verdict.to_string().lines().count())
}

/// The `succeeds` rows: the command line is accepted and the printed answer has three lines.
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// The `refuses` rows: the command line is refused with the expected outcome.
#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
