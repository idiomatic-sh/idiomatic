//! Check strict canonical root resolution and path containment on `query run` connections.

use super::MissingContributionService;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_engine::missing::interface::MissingServicePort as _;
use ryo_language::author::types::{FilePath, RootPath};
#[cfg(unix)]
use std::io::{Error as IoError, ErrorKind};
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
            let outside = tempfile::tempdir().map_err(|_err| "outside tempdir failed")?;
            let secret = outside.path().join("secret.txt");
            std::fs::write(&secret, "outside").map_err(|_err| "write secret failed")?;
            let root = RootPath::from(dir.path().to_string_lossy().into_owned());
            let given_msg = MissingContributionService::given_only()
                .missing_contribution(&root, &FilePath::from(String::from("absent.rs")));
            let escape_msg = MissingContributionService::disk()
                .missing_contribution(&root, &FilePath::from(String::from("../etc/passwd")));
            #[cfg(unix)]
            let symlink_escape_ok = {
                let link_file = dir.path().join("escape_link.rs");
                std::os::unix::fs::symlink(&secret, &link_file)
                    .map_err(|_err| "symlink file failed")?;
                let link_dir = dir.path().join("escape_dir");
                std::os::unix::fs::symlink(outside.path(), &link_dir)
                    .map_err(|_err| "symlink dir failed")?;
                let inside = dir.path().join("inside");
                std::fs::create_dir_all(&inside).map_err(|_err| "mkdir inside failed")?;
                let dangling_rel = inside.join("link");
                std::os::unix::fs::symlink("../../outside/missing", &dangling_rel)
                    .map_err(|_err| "dangling relative symlink failed")?;
                let root_dangling_rel = dir.path().join("root_dangling");
                std::os::unix::fs::symlink("../outside/missing", &root_dangling_rel)
                    .map_err(|_err| "root dangling relative symlink failed")?;
                let alias_dot = dir.path().join("alias");
                std::os::unix::fs::symlink(".", &alias_dot)
                    .map_err(|_err| "alias dot symlink failed")?;
                let alias_escape = dir.path().join("alias_link");
                std::os::unix::fs::symlink("alias/../outside/file", &alias_escape)
                    .map_err(|_err| "alias escape symlink failed")?;
                let missing_escape = dir.path().join("missing_escape");
                std::os::unix::fs::symlink("missing/../escape_link.rs", &missing_escape)
                    .map_err(|_err| "missing escape symlink failed")?;
                let regular_file = dir.path().join("regular_file.rs");
                std::fs::write(&regular_file, "fn main() {}")
                    .map_err(|_err| "write regular file failed")?;
                let other_file = dir.path().join("other.rs");
                std::fs::write(&other_file, "fn other() {}")
                    .map_err(|_err| "write other file failed")?;
                let regular_traverse = dir.path().join("regular_traverse");
                std::os::unix::fs::symlink("regular_file.rs/../other.rs", &regular_traverse)
                    .map_err(|_err| "regular traverse symlink failed")?;
                let file_msg = MissingContributionService::disk()
                    .missing_contribution(&root, &FilePath::from(String::from("escape_link.rs")));
                let dir_msg = MissingContributionService::disk().missing_contribution(
                    &root,
                    &FilePath::from(String::from("escape_dir/missing.rs")),
                );
                let dangling_inside_msg = MissingContributionService::disk()
                    .missing_contribution(&root, &FilePath::from(String::from("inside/link")));
                let dangling_root_msg = MissingContributionService::disk()
                    .missing_contribution(&root, &FilePath::from(String::from("root_dangling")));
                let alias_escape_msg = MissingContributionService::disk()
                    .missing_contribution(&root, &FilePath::from(String::from("alias_link")));
                let missing_escape_msg = MissingContributionService::disk()
                    .missing_contribution(&root, &FilePath::from(String::from("missing_escape")));
                let regular_traverse_msg = MissingContributionService::disk()
                    .missing_contribution(&root, &FilePath::from(String::from("regular_traverse")));
                let expected_not_dir = IoError::from(ErrorKind::NotADirectory).to_string();
                file_msg.as_ref().contains("escapes")
                    && dir_msg.as_ref().contains("escapes")
                    && dangling_inside_msg.as_ref().contains("escapes")
                    && dangling_root_msg.as_ref().contains("escapes")
                    && alias_escape_msg.as_ref().contains("escapes")
                    && missing_escape_msg.as_ref() != "cannot read the file"
                    && !missing_escape_msg.as_ref().contains("escapes")
                    && regular_traverse_msg.as_ref() == expected_not_dir
            };
            #[cfg(not(unix))]
            let symlink_escape_ok = true;
            Ok(given_msg.as_ref() == "cannot read the file"
                && escape_msg.as_ref().contains("escapes")
                && symlink_escape_ok)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
