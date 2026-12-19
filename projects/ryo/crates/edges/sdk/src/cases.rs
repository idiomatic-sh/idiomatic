//! The crate's test support: the rows every `*_test.rs` states its cases in, and the one `run` that checks them.
use instrumentation::recording::Recorder;
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use std::fmt::Debug;
use std::panic::AssertUnwindSafe;

/// The case word of a row: the four a part's cases are named with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// The operation completes and answers the expected value.
    Succeeds,
    /// The input is refused with the expected error variant.
    Refuses,
    /// A dependency fails and its failure becomes the expected error variant.
    Fails,
    /// A weaker implementation is supplied and the expected error variant rejects it.
    Rejects,
}

/// What a row expects: a value or a full error.
#[derive(Debug)]
pub(crate) enum Expect<V, E> {
    /// The value the subject answers, compared by equality.
    Value(V),
    /// The error the subject fails with, compared in full by equality.
    Error(E),
}

/// What a case shows, in the product's nouns.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaseName(pub(crate) &'static str);

/// One row of a part's cases.
#[derive(Debug)]
pub(crate) struct Case<I, V, E> {
    /// What the case shows.
    pub(crate) name: CaseName,
    /// The row's one case word.
    pub(crate) word: Word,
    /// Builds the row's input from the fixtures or a constructor.
    pub(crate) input: fn() -> I,
    /// The expected value or error.
    pub(crate) expect: Expect<V, E>,
}

/// Runs every row of `cases` whose word is `word` through `subject` and asserts its expectation.
///
/// A `Succeeds` row expects a `Value` and every other word expects an `Error`; a row that names
/// the other kind is a failure of the table, reported with the row's name. An `Error` is compared by value, in full. A word no row has
/// is a failure too: a runner with nothing to run proves nothing.
///
/// Every row runs: a row that fails (or whose subject panics) does not hide the rows after it, and the one panic names every failed row.
///
/// # Panics
///
/// When a row's expectation is not met, or its kind does not match its word.
pub(crate) fn run<I, V, E>(cases: &[Case<I, V, E>], word: Word, subject: impl Fn(I) -> Result<V, E>)
where
    V: PartialEq + Debug,
    E: PartialEq + Debug,
{
    assert!(
        cases.iter().any(|case| case.word == word),
        "no row has the case word {word:?}: a runner with nothing to run proves nothing"
    );
    let mut failed: Vec<String> = Vec::new();
    for case in cases.iter().filter(|case| case.word == word) {
        let kind_matches = match &case.expect {
            Expect::Value(_) => case.word == Word::Succeeds,
            Expect::Error(_) => [Word::Refuses, Word::Fails, Word::Rejects].contains(&case.word),
        };
        if !kind_matches {
            failed.push(format!(
                "{}: a {:?} row expects the wrong kind\n",
                case.name.0, case.word
            ));
            continue;
        }
        let Ok(answer) = std::panic::catch_unwind(AssertUnwindSafe(|| subject((case.input)())))
        else {
            failed.push(format!("{}: the subject panicked\n", case.name.0));
            continue;
        };
        let met = match (&case.expect, &answer) {
            (Expect::Value(expected), Ok(actual)) => expected == actual,
            (Expect::Error(expected), Err(actual)) => expected == actual,
            _ => false,
        };
        if !met {
            failed.push(format!(
                "{}: expected {:?}, answered {:?}\n",
                case.name.0, case.expect, answer
            ));
        }
    }
    assert!(
        failed.is_empty(),
        "{} row(s) of {word:?} failed:\n{}",
        failed.len(),
        failed.concat()
    );
}

/// Check that a command's chosen grammar reports both paths to its supplied recorder.
pub(crate) fn check_grammar<S>(build: impl FnOnce(Recorder) -> S)
where
    S: RyoQlSyntaxServicePort,
{
    let kit = Recorder::default();
    let reader = build(kit.clone());
    let _program = reader
        .read("let hits = source(); emit hits subject file key(file);".into())
        .expect("root with a call");
    let _module = reader
        .read_fragment(
            &QuerySourceId::from(QueryView::from("lib.ryoql")),
            r#"output relation<file:file>; let hits=select file from "function"; return hits;"#
                .into(),
        )
        .expect("named fragment with a select");
    let snapshot = kit.snapshot().expect("balanced document reads");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for point in [
        "ryoql.syntax.read",
        "ryoql.syntax.fragment",
        "ryo_ryoql::program_text::service::program",
        "ryo_ryoql::program_text::service::fragment_program",
        "ryo_ryoql::program_line::service::emit_line",
        "ryo_ryoql::query_tokens::service::call",
        "ryo_ryoql::program::service::assign_root",
    ] {
        assert_eq!(
            points.get(point).map(|sample| sample.calls),
            Some(1),
            "{point}"
        );
    }
    assert_eq!(
        points["ryo_ryoql::query_syntax::service::expression"].calls,
        2
    );
}
