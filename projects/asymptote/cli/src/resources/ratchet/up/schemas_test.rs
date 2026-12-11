//! What the schemas of `up` accept and refuse: the reason, and each `--at` as `check` prints a violation.

use clap::error::ErrorKind;

use super::super::command::UpArguments;
use super::UpSchemaError;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// The command line, after `up`.
type Input = Vec<&'static str>;
/// The locations the request selects, `path:line`, joined.
type Value = std::borrow::Cow<'static, str>;
/// Who refused the line: the parser, with the kind of its error, or the schemas.
type Failure = Refused;

/// Who refused a command line.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Refused {
    /// The command line parser, with the kind of error it gave.
    Line(ErrorKind),
    /// The schemas, with their error.
    Schema(UpSchemaError),
}

/// Reads a command line into this command's arguments.
#[derive(clap::Parser)]
struct Line {
    /// The arguments the line parses into.
    #[command(flatten)]
    arguments: UpArguments,
    /// The dry run the line chose, which the command tree reads into the edge.
    #[command(flatten)]
    dry_run: crate::output::dry_run::DryRunSwitch,
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_at_as_check_prints_it_drops_its_column"),
        word: Word::Succeeds,
        input: || {
            vec![
                "--reason",
                "why",
                "--at",
                "src/a.rs:12:5",
                "--at",
                "./b.rs:3",
            ]
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed("src/a.rs:12 b.rs:3")),
    },
    Case {
        name: CaseName("selectors_without_an_at_select_no_location"),
        word: Word::Succeeds,
        input: || {
            vec![
                "--reason", "why", "--rule", "r", "--path", "src/**", "--tool", "lint",
            ]
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("up_takes_no_tolerance_the_tool_s_spread_gives_it"),
        word: Word::Refuses,
        input: || vec!["--reason", "why", "--tolerance-percent", "12.5"],
        expect: Expect::error(Refused::Line(ErrorKind::UnknownArgument)),
    },
    Case {
        name: CaseName("an_at_without_a_line_is_refused"),
        word: Word::Refuses,
        input: || vec!["--reason", "why", "--at", "src/a.rs"],
        expect: Expect::Refusal(|refused| matches!(refused, Refused::Schema(UpSchemaError::At(_)))),
    },
    Case {
        name: CaseName("an_at_with_line_zero_is_refused"),
        word: Word::Refuses,
        input: || vec!["--reason", "why", "--at", "src/a.rs:0"],
        expect: Expect::Refusal(|refused| matches!(refused, Refused::Schema(UpSchemaError::At(_)))),
    },
    Case {
        name: CaseName("a_blank_reason_is_refused"),
        word: Word::Refuses,
        input: || vec!["--reason", " "],
        expect: Expect::error(Refused::Schema(UpSchemaError::BlankReason)),
    },
    Case {
        name: CaseName("no_reason_is_refused"),
        word: Word::Refuses,
        input: Vec::new,
        expect: Expect::error(Refused::Line(ErrorKind::MissingRequiredArgument)),
    },
    Case {
        name: CaseName("perf_only_up_summary_omits_empty_sarif_counters"),
        word: Word::Succeeds,
        input: || vec!["summary:perf-only"],
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "recorded perf bench/check: wall-ms best 100\n1 perf recorded\n",
        )),
    },
    Case {
        name: CaseName("perf_only_up_plan_summary_uses_would_record"),
        word: Word::Succeeds,
        input: || vec!["summary:perf-plan"],
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "would record perf bench/check: wall-ms best 100\n1 perf would record\n",
        )),
    },
    Case {
        name: CaseName("mixed_up_summary_with_left_keeps_sarif_and_perf_counters"),
        word: Word::Succeeds,
        input: || vec!["summary:mixed"],
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "recorded perf bench/check: wall-ms best 100\nleft src/a.rs:1: lint/r\n0 recorded, 1 new left; 1 perf recorded\n",
        )),
    },
    Case {
        name: CaseName("mixed_up_summary_with_recorded_keeps_sarif_and_perf_counters"),
        word: Word::Succeeds,
        input: || vec!["summary:mixed-recorded"],
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "recorded src/a.rs: lint/r (1)\nrecorded perf bench/check: wall-ms best 100\n1 recorded, 0 new left; 1 perf recorded\n",
        )),
    },
    Case {
        name: CaseName("empty_up_summary_keeps_zero_sarif_counters"),
        word: Word::Succeeds,
        input: || vec!["summary:empty"],
        expect: Expect::Value(std::borrow::Cow::Borrowed("0 recorded, 0 new left\n")),
    },
];

/// The places the request of the row's command line selects, `path:line`, joined.
fn told(line: Input) -> Result<String, Failure> {
    let parsed = <Line as clap::Parser>::try_parse_from(std::iter::once("up").chain(line))
        .map_err(|error| Refused::Line(error.kind()))?;
    let root = asymptote_values::domain::manifest::types::ProductRoot("/repo".into());
    let edge = crate::edge::Edge {
        here: root.clone(),
        start: root,
        store: std::path::PathBuf::from(asymptote_values::domain::operations::constants::CACHE),
        build: asymptote_core::outbound::check_store::types::Build("test".into()),
        format: crate::output::Format::Terminal,
        writing: if parsed.dry_run.dry_run() {
            asymptote_core::domain::ratchet::types::Writing::DryRun
        } else {
            asymptote_core::domain::ratchet::types::Writing::Write
        },
    };
    let request = super::request(
        parsed.arguments.reason,
        parsed.arguments.rule,
        parsed.arguments.path,
        parsed.arguments.tool,
        parsed.arguments.at,
        parsed.arguments.plan,
        &edge,
    )
    .map_err(Refused::Schema)?;
    let places = request
        .selectors
        .at
        .iter()
        .map(|at| format!("{}:{}", at.path.0, at.line.0))
        .collect::<Vec<_>>()
        .join(" ");
    Ok(places)
}

/// Renders a synthetic `UpReportSchema` for summary formatting cases.
fn summary_case(kind: &str) -> String {
    let perf_row = || super::PerfRecordSchema {
        tool: "bench".to_owned(),
        benchmark: "check".to_owned(),
        measure: "wall-ms".to_owned(),
        best: 100.0_f64,
    };
    let left_row = || crate::output::schemas::ViolationSchema {
        path: "src/a.rs".to_owned(),
        line: Some(1),
        column: None,
        tool: "lint".to_owned(),
        rule: "r".to_owned(),
        message: "m".to_owned(),
        status: "new".to_owned(),
        level: "warning".to_owned(),
        fingerprint: None,
        count: None,
        remaining: None,
    };
    let schema = match kind {
        "summary:perf-only" => super::UpReportSchema {
            recorded: Vec::new(),
            perf: vec![perf_row()],
            left: Vec::new(),
            written: true,
            compacted: false,
        },
        "summary:perf-plan" => super::UpReportSchema {
            recorded: Vec::new(),
            perf: vec![perf_row()],
            left: Vec::new(),
            written: false,
            compacted: false,
        },
        "summary:mixed" => super::UpReportSchema {
            recorded: Vec::new(),
            perf: vec![perf_row()],
            left: vec![left_row()],
            written: true,
            compacted: false,
        },
        "summary:mixed-recorded" => super::UpReportSchema {
            recorded: vec![crate::output::schemas::ViolationSchema {
                line: None,
                status: "accepted".to_owned(),
                count: Some(1),
                ..left_row()
            }],
            perf: vec![perf_row()],
            left: Vec::new(),
            written: true,
            compacted: false,
        },
        _ => super::UpReportSchema {
            recorded: Vec::new(),
            perf: Vec::new(),
            left: Vec::new(),
            written: true,
            compacted: false,
        },
    };
    schema.to_string()
}

/// Answers the row's command line with the places it selects, or renders a summary formatting case.
fn subject(input: Input) -> Result<Value, Failure> {
    if let Some(kind) = input.first().filter(|head| head.starts_with("summary:")) {
        return Ok(std::borrow::Cow::Owned(summary_case(kind)));
    }
    told(input).map(std::borrow::Cow::Owned)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
