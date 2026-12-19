//! Check strict canonical root resolution and path containment on `query run` connections.

use super::MissingContributionService;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_engine::missing::interface::MissingServicePort as _;
use ryo_language::author::types::{FilePath, RootPath};
use std::path::PathBuf;

/// Input case for `run::connections::connect()`.
#[derive(Clone, Copy)]
enum RootCase {
    /// Existing temporary directory resolves to a canonical UTF-8 root.
    ExistingDir,
    /// Empty path produces no canonical root key.
    EmptyPath,
    /// Non-existent intermediate `..` traversal is never lexically collapsed onto an existing dir.
    MissingParentDotDot,
    /// `GivenOnly` missing-contribution probe never opens files on disk and rejects escapes.
    GivenOnlyAndContainment,
}

type Input = RootCase;
type Value = bool;
type Failure = &'static str;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("existing directory canonicalizes to a non-empty root key"),
        word: Word::Succeeds,
        input: || RootCase::ExistingDir,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("empty path returns no canonical root key"),
        word: Word::Succeeds,
        input: || RootCase::EmptyPath,
        expect: Expect::Value(false),
    },
    Case {
        name: CaseName("missing parent with dot-dot does not lexically collapse to existing dir"),
        word: Word::Succeeds,
        input: || RootCase::MissingParentDotDot,
        expect: Expect::Value(false),
    },
    Case {
        name: CaseName("GivenOnly never touches disk and Disk rejects escaping paths"),
        word: Word::Succeeds,
        input: || RootCase::GivenOnlyAndContainment,
        expect: Expect::Value(true),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let conn = super::connect();
    match input {
        RootCase::ExistingDir => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            Ok(conn.canonical_root_key(dir.path()).is_some())
        }
        RootCase::EmptyPath => Ok(conn.canonical_root_key(&PathBuf::new()).is_some()),
        RootCase::MissingParentDotDot => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let bogus = dir.path().join("missing-dir").join("..");
            Ok(conn.canonical_root_key(&bogus).is_some())
        }
        RootCase::GivenOnlyAndContainment => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let root = RootPath::from(dir.path().to_string_lossy().into_owned());
            let given_msg = MissingContributionService::given_only()
                .missing_contribution(&root, &FilePath::from(String::from("absent.rs")));
            let escape_msg = MissingContributionService::disk()
                .missing_contribution(&root, &FilePath::from(String::from("../etc/passwd")));
            Ok(given_msg.as_ref() == "cannot read the file"
                && escape_msg.as_ref().contains("escapes"))
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
