//! What `query validate` promises its caller, one row of `CASES` for each case it has.
use super::interface::{ValidateArguments, ValidateCommandServicePort as _};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::languages::LanguageRegistry;
use crate::outcome::Outcome;
use crate::output::progress::ProgressSlot;
use crate::output::render::factory as render_factory;
use crate::output::render::types::{Destination, Format, Held};
use clap::Parser;
use instrumentation::recording::Recorder;
use ryo_language::ProjectInputsServicePort as _;
use std::borrow::Cow;

/// The command line or a check of the selected grammar.
enum CaseInput {
    /// Run the parsed command line.
    Line(Vec<&'static str>),
    /// Verify both grammar paths report to the command recorder.
    Grammar,
}
/// Row input for the command case table.
type Input = CaseInput;
/// Exact terminal answer for the command or no output for the grammar check.
type Value = Cow<'static, str>;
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
        expect: Expect::Value(Cow::Borrowed("")),
    },
    Case {
        name: CaseName("prints_ok_for_valid_text"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--text", VALID]),
        expect: Expect::Value(Cow::Borrowed(
            "ok\nrelations: function\noperators: select\n",
        )),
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
        cases::check_grammar(crate::factory::syntax);
        return Ok(Cow::Borrowed(""));
    };
    let parsed = <Line as Parser>::try_parse_from(std::iter::once("ryo").chain(line))
        .map_err(|_refused| Outcome::Error)?;
    let kit = Recorder::default();
    let held = Held::default();
    let output = render_factory::render(
        Format::Terminal,
        ProgressSlot::default(),
        Destination::Captured(held.clone()),
        kit.clone(),
    );
    let registered = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("all nine languages link");
    let command = crate::factory::validation(registered.languages, kit.clone(), output);
    let expected = u64::from(!parsed.arguments.text.trim().is_empty());
    let outcome = command.run(parsed.arguments);
    let snapshot = kit.snapshot().expect("balanced validation");
    let worker = snapshot
        .threads
        .get(&std::thread::current().id())
        .expect("command thread");
    assert_eq!(worker.points["cli.query.validate"].calls, 1);
    let declarations = worker
        .points
        .get("validate.declarations")
        .map_or(0, |point| point.calls);
    assert_eq!(declarations, expected);
    let answer = String::from_utf8(held.take()).expect("UTF-8 validation report");
    if outcome != Outcome::Success {
        assert!(answer.is_empty(), "refusal wrote a success answer");
        return Err(outcome);
    }
    Ok(Cow::Owned(answer))
}

/// The `succeeds` rows: the command line is accepted and the printed answer has three lines.
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

/// The `refuses` rows: the command line is refused with the expected outcome.
#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
