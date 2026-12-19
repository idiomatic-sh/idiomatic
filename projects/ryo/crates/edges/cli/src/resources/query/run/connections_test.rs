//! Unit proofs for `query run` connection helpers (`CliMissingContributionService`, `origin_scope`).
use super::{CliMissingContributionService, OriginScope, ROOT_SOURCE_ID};
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_engine::missing::interface::MissingServicePort as _;
use ryo_language::author::types::{FilePath, RootPath};
use ryo_ryoql::query_tokens::types::{
    ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryTraceSite, QueryView,
};
use std::convert::Infallible;
use std::fs;
use tempfile::TempDir;

/// Test cases exercising `query run` connection helpers.
#[derive(Clone, Copy)]
enum ConnectionCase {
    /// A `..` path component is refused before touching the filesystem.
    ParentEscape,
    /// An absolute path component is refused before touching the filesystem.
    AbsoluteEscape,
    /// A nonexistent relative file inside the root reports an OS error message.
    MissingFile,
    /// An existing readable relative file reports the fallback message.
    ExistingFile,
    /// Root query origin with an empty trace classifies as `OriginScope::Root`.
    RootOrigin,
    /// Imported module origin classifies as `OriginScope::External`.
    ImportedOrigin,
    /// Root query origin with a non-empty trace classifies as `OriginScope::External`.
    TracedOrigin,
}

/// Observed classification returned by the connection helper under test.
#[derive(Debug, PartialEq, Eq)]
enum ConnectionOutcome {
    /// Path escaped the repository root.
    EscapesRoot,
    /// File existed on disk when probed.
    ReadableFallback,
    /// Missing file produced a non-empty filesystem error message.
    FilesystemError,
    /// Origin classified by `origin_scope`.
    Scope(OriginScope),
}

/// Input case selected from [`CASES`].
type Input = ConnectionCase;
/// Expected observed outcome.
type Value = ConnectionOutcome;
/// Connection helper proofs do not fail with an error type.
type Failure = Infallible;

/// Every `query run` connection helper behavior checked through the table runner.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parent traversal is rejected as escaping root"),
        word: Word::Succeeds,
        input: || ConnectionCase::ParentEscape,
        expect: Expect::Value(ConnectionOutcome::EscapesRoot),
    },
    Case {
        name: CaseName("absolute path is rejected as escaping root"),
        word: Word::Succeeds,
        input: || ConnectionCase::AbsoluteEscape,
        expect: Expect::Value(ConnectionOutcome::EscapesRoot),
    },
    Case {
        name: CaseName("missing relative file reports filesystem error"),
        word: Word::Succeeds,
        input: || ConnectionCase::MissingFile,
        expect: Expect::Value(ConnectionOutcome::FilesystemError),
    },
    Case {
        name: CaseName("existing readable file reports fallback message"),
        word: Word::Succeeds,
        input: || ConnectionCase::ExistingFile,
        expect: Expect::Value(ConnectionOutcome::ReadableFallback),
    },
    Case {
        name: CaseName("root source with empty trace is root scope"),
        word: Word::Succeeds,
        input: || ConnectionCase::RootOrigin,
        expect: Expect::Value(ConnectionOutcome::Scope(OriginScope::Root)),
    },
    Case {
        name: CaseName("imported module source is external scope"),
        word: Word::Succeeds,
        input: || ConnectionCase::ImportedOrigin,
        expect: Expect::Value(ConnectionOutcome::Scope(OriginScope::External)),
    },
    Case {
        name: CaseName("root source with non-empty trace is external scope"),
        word: Word::Succeeds,
        input: || ConnectionCase::TracedOrigin,
        expect: Expect::Value(ConnectionOutcome::Scope(OriginScope::External)),
    },
];

/// Runs one connection helper proof case and returns its classified outcome.
fn subject(case: Input) -> Value {
    let span = QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(1_usize),
    };
    let root_id = QuerySourceId::from(QueryView::from(ROOT_SOURCE_ID));
    let imported_id = QuerySourceId::from(QueryView::from("imported.ryo"));
    let path = match case {
        ConnectionCase::RootOrigin => {
            return ConnectionOutcome::Scope(super::origin_scope(&QueryOrigin {
                source_id: root_id,
                span,
                trace: QueryTrace::default(),
            }));
        }
        ConnectionCase::ImportedOrigin => {
            return ConnectionOutcome::Scope(super::origin_scope(&QueryOrigin {
                source_id: imported_id,
                span,
                trace: QueryTrace::default(),
            }));
        }
        ConnectionCase::TracedOrigin => {
            return ConnectionOutcome::Scope(super::origin_scope(&QueryOrigin {
                source_id: root_id,
                span,
                trace: QueryTrace::from(vec![QueryTraceSite {
                    source_id: imported_id.clone(),
                    span,
                    target_id: imported_id,
                }]),
            }));
        }
        ConnectionCase::ParentEscape => Some("../secret.rs"),
        ConnectionCase::AbsoluteEscape => Some("/etc/passwd"),
        ConnectionCase::MissingFile => Some("missing.rs"),
        ConnectionCase::ExistingFile => None,
    };
    let dir = TempDir::new().expect("create temp root");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let file = if let Some(raw) = path {
        FilePath::from(raw.to_owned())
    } else {
        fs::write(dir.path().join("present.rs"), "fn main() {}\n").expect("write fixture");
        FilePath::from("present.rs".to_owned())
    };
    let message = CliMissingContributionService.missing_contribution(&root, &file);
    let text = message.as_ref();
    if text == "path escapes repository root" {
        ConnectionOutcome::EscapesRoot
    } else if text == "cannot read the file" {
        ConnectionOutcome::ReadableFallback
    } else {
        assert!(
            !text.is_empty(),
            "missing file should report a non-empty OS error message"
        );
        ConnectionOutcome::FilesystemError
    }
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, |case| Ok(subject(case)));
}
