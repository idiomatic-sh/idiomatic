//! What the schemas of this output print: a violation of a run and a record of the lock, each as the one row every
//! command prints, as JSON reads it, and where a row is as a compiler prints it.

use asymptote_values::domain::operations::types::{Count, Day, Provenance, Reason, Record};
use asymptote_values::domain::violations::types::{
    ColumnNumber, Fingerprint, Fingerprinted, Id, Key, Level, LineNumber, MessageText, Place,
    RepoPath, RuleId, Standing, Suppression, ToolId, Violation,
};

use crate::cases::{Case, CaseName, Expect, Word, run};

/// Which row or helper is tested.
#[derive(Clone, Copy, Debug)]
enum Row {
    /// A violation at a line and column, its fingerprint known.
    Violation,
    /// A violation of a whole file, its fingerprint unknown.
    WholeFile,
    /// A record of the lock.
    Record,
    /// `root_flag` with `here` and `start`.
    RootFlag(&'static str, &'static str),
    /// `rooted_command` on a command string with a root flag.
    RootedCommand(&'static str, &'static str),
    /// `rooted_backticks` on a help sentence with a root flag.
    RootedBackticks(&'static str, &'static str),
}

/// The row asked for.
type Input = Row;
/// Where it is, then its JSON.
type Value = std::borrow::Cow<'static, str>;
/// Printing a row cannot fail.
type Failure = std::convert::Infallible;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_violation_prints_its_place_and_its_fingerprint"),
        word: Word::Succeeds,
        input: || Row::Violation,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            r#"src/a.rs:3:2 {"path":"src/a.rs","line":3,"column":2,"tool":"lint","rule":"r","message":"m","status":"new","level":"warning","fingerprint":"00000000000000ff"}"#,
        )),
    },
    Case {
        name: CaseName("a_violation_of_a_whole_file_has_no_place_and_no_fingerprint"),
        word: Word::Succeeds,
        input: || Row::WholeFile,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            r#"src/a.rs {"path":"src/a.rs","line":null,"column":null,"tool":"lint","rule":"r","message":"m","status":"new","level":"warning"}"#,
        )),
    },
    Case {
        name: CaseName("a_record_prints_its_fingerprint_and_its_count"),
        word: Word::Succeeds,
        input: || Row::Record,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            r#"src/b.rs {"path":"src/b.rs","line":null,"column":null,"tool":"lint","rule":"r","message":"m","status":"accepted","level":"error","fingerprint":"00000000000000ff","count":2}"#,
        )),
    },
    Case {
        name: CaseName("root_flag_is_empty_for_default_root"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo"),
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("root_flag_is_empty_for_explicit_dot"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/."),
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("root_flag_is_empty_for_explicit_dot_slash"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/./"),
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("root_flag_formats_relative_subpath_unquoted"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/projects/asymptote"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(" --root projects/asymptote")),
    },
    Case {
        name: CaseName("root_flag_normalizes_dot_slash_and_trailing_slash"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/./projects/asymptote/"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(" --root projects/asymptote")),
    },
    Case {
        name: CaseName("root_flag_keeps_dot_slash_for_leading_dash_directory"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/./-x"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(" --root ./-x")),
    },
    Case {
        name: CaseName("root_flag_shell_quotes_paths_with_spaces"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/my projects/app"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(" --root 'my projects/app'")),
    },
    Case {
        name: CaseName("root_flag_escapes_single_quotes"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/repo/it's/app"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(r" --root 'it'\''s/app'")),
    },
    Case {
        name: CaseName("root_flag_keeps_external_absolute_root"),
        word: Word::Succeeds,
        input: || Row::RootFlag("/repo", "/other/product/"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(" --root /other/product")),
    },
    Case {
        name: CaseName("rooted_command_inserts_root_after_subcommand"),
        word: Word::Succeeds,
        input: || Row::RootedCommand("asymptote check --fix", " --root projects/asymptote"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "asymptote check --root projects/asymptote --fix",
        )),
    },
    Case {
        name: CaseName("rooted_command_appends_root_to_bare_subcommand"),
        word: Word::Succeeds,
        input: || Row::RootedCommand("asymptote check", " --root projects/asymptote"),
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "asymptote check --root projects/asymptote",
        )),
    },
    Case {
        name: CaseName("rooted_backticks_rewrites_each_asymptote_command_only"),
        word: Word::Succeeds,
        input: || {
            Row::RootedBackticks(
                "run `asymptote check --fix` or `asymptote check --dry-run` (not `git status`)",
                " --root projects/asymptote",
            )
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "run `asymptote check --root projects/asymptote --fix` or `asymptote check --root projects/asymptote --dry-run` (not `git status`)",
        )),
    },
];

/// The violation every row of a run starts from, at `place`.
fn found(place: Place, fingerprint: Fingerprinted) -> Violation {
    Violation {
        path: RepoPath("src/a.rs".into()),
        place,
        tool: ToolId("lint".into()),
        rule: RuleId("r".into()),
        level: Level::Warning,
        suppression: Suppression::Unsuppressed,
        message: MessageText("m".into()),
        fingerprint,
    }
}

/// Prints the row or helper result asked for.
#[expect(
    clippy::unnecessary_wraps,
    reason = "every part's runner takes a subject that answers a Result, as `run` states it; these rows only succeed"
)]
fn subject(input: Input) -> Result<Value, Failure> {
    let row = match input {
        Row::RootFlag(here, start) => {
            let edge = crate::edge::Edge {
                start: asymptote_values::domain::manifest::types::ProductRoot(start.into()),
                here: asymptote_values::domain::manifest::types::ProductRoot(here.into()),
                store: std::path::PathBuf::from(
                    asymptote_values::domain::operations::constants::CACHE,
                ),
                build: asymptote_core::outbound::check_store::types::Build("test".into()),
                format: crate::output::Format::Terminal,
                writing: asymptote_core::domain::ratchet::types::Writing::Write,
            };
            return Ok(std::borrow::Cow::Owned(super::root_flag(&edge)));
        }
        Row::RootedCommand(command, flag) => {
            return Ok(std::borrow::Cow::Owned(super::rooted_command(
                command, flag,
            )));
        }
        Row::RootedBackticks(text, flag) => {
            return Ok(std::borrow::Cow::Owned(super::rooted_backticks(text, flag)));
        }
        Row::Violation => super::violation(
            &found(
                Place::At(LineNumber(3), ColumnNumber(2)),
                Fingerprinted::Known(Fingerprint(255)),
            ),
            "new",
        ),
        Row::WholeFile => super::violation(&found(Place::File, Fingerprinted::Unknown), "new"),
        Row::Record => super::record(
            &Record {
                id: Id("x".into()),
                key: Key {
                    tool: ToolId("lint".into()),
                    rule: RuleId("r".into()),
                    path: RepoPath("src/b.rs".into()),
                    level: Level::Error,
                    standing: Standing::Reported,
                    fingerprint: Fingerprint(255),
                },
                count: Count(2),
                message: MessageText("m".into()),
                since_rev: Provenance::Unknown,
                since: Day("2026-10-28".into()),
                reasons: vec![Reason("why".into())],
            },
            "accepted",
        ),
    };
    let json = serde_json::to_string(&row).expect("a row serializes");
    Ok(std::borrow::Cow::Owned(format!(
        "{} {json}",
        super::place(&row)
    )))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
