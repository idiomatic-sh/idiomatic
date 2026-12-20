//! Check strict canonical root resolution and path containment on `query run` connections.

use super::MissingContributionService;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_engine::missing::interface::MissingServicePort as _;
use ryo_language::author::types::{FilePath, RootPath};
use std::io::{Error as IoError, ErrorKind};
#[cfg(unix)]
use std::path::Path;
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
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("missing parent with dot-dot does not lexically collapse to existing dir"),
        word: Word::Succeeds,
        input: || RootCase::MissingParentDotDot,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("GivenOnly never touches disk and Disk rejects escaping paths"),
        word: Word::Succeeds,
        input: || RootCase::GivenOnlyAndContainment,
        expect: Expect::Value(true),
    },
];

#[cfg(unix)]
fn check_unix_symlink_escapes(
    dir: &Path,
    outside: &Path,
    secret: &Path,
    root: &RootPath,
) -> Result<bool, Failure> {
    let link_file = dir.join("escape_link.rs");
    std::os::unix::fs::symlink(secret, &link_file).map_err(|_err| "symlink file failed")?;
    let link_dir = dir.join("escape_dir");
    std::os::unix::fs::symlink(outside, &link_dir).map_err(|_err| "symlink dir failed")?;
    let inside = dir.join("inside");
    std::fs::create_dir_all(&inside).map_err(|_err| "mkdir inside failed")?;
    let dangling_rel = inside.join("link");
    std::os::unix::fs::symlink("../../outside/missing", &dangling_rel)
        .map_err(|_err| "dangling relative symlink failed")?;
    let root_dangling_rel = dir.join("root_dangling");
    std::os::unix::fs::symlink("../outside/missing", &root_dangling_rel)
        .map_err(|_err| "root dangling relative symlink failed")?;
    let alias_dot = dir.join("alias");
    std::os::unix::fs::symlink(".", &alias_dot).map_err(|_err| "alias dot symlink failed")?;
    let alias_escape = dir.join("alias_link");
    std::os::unix::fs::symlink("alias/../outside/file", &alias_escape)
        .map_err(|_err| "alias escape symlink failed")?;
    let missing_escape = dir.join("missing_escape");
    std::os::unix::fs::symlink("missing/../escape_link.rs", &missing_escape)
        .map_err(|_err| "missing escape symlink failed")?;
    let regular_file = dir.join("regular_file.rs");
    std::fs::write(&regular_file, "fn main() {}").map_err(|_err| "write regular file failed")?;
    let other_file = dir.join("other.rs");
    std::fs::write(&other_file, "fn other() {}").map_err(|_err| "write other file failed")?;
    let regular_traverse = dir.join("regular_traverse");
    std::os::unix::fs::symlink("regular_file.rs/../other.rs", &regular_traverse)
        .map_err(|_err| "regular traverse symlink failed")?;
    let root_alias = outside.join("root_alias");
    std::os::unix::fs::symlink(dir, &root_alias).map_err(|_err| "root alias symlink failed")?;
    let abs_file_link = dir.join("abs_file_link");
    std::os::unix::fs::symlink(root_alias.join("regular_file.rs"), &abs_file_link)
        .map_err(|_err| "abs file link failed")?;
    let abs_file_traverse = dir.join("abs_file_traverse");
    std::os::unix::fs::symlink("abs_file_link/../other.rs", &abs_file_traverse)
        .map_err(|_err| "abs file traverse symlink failed")?;
    let probe = MissingContributionService::disk();
    let expected_not_dir = IoError::from(ErrorKind::NotADirectory).to_string();
    let check = |name: &str| probe.missing_contribution(root, &FilePath::from(String::from(name)));
    Ok(check("escape_link.rs").as_ref().contains("escapes")
        && check("escape_dir/missing.rs").as_ref().contains("escapes")
        && check("inside/link").as_ref().contains("escapes")
        && check("root_dangling").as_ref().contains("escapes")
        && check("alias_link").as_ref().contains("escapes")
        && check("missing_escape").as_ref() != "cannot read the file"
        && !check("missing_escape").as_ref().contains("escapes")
        && check("regular_traverse").as_ref() == expected_not_dir
        && check("abs_file_traverse").as_ref() == expected_not_dir)
}

fn subject(input: Input) -> Result<Value, Failure> {
    let conn = super::connect();
    match input {
        RootCase::ExistingDir => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            Ok(matches!(conn.canonical_root_key(dir.path()), Ok(Some(_))))
        }
        RootCase::EmptyPath => Ok(matches!(conn.canonical_root_key(&PathBuf::new()), Ok(None))),
        RootCase::MissingParentDotDot => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let existing = dir.path().join("existing");
            std::fs::create_dir_all(&existing).map_err(|_err| "create existing directory")?;
            let missing = IoError::from(ErrorKind::NotFound).to_string();
            for suffix in [
                "missing/../existing",
                "missing/sub/..",
                "missing/sub/../../existing",
            ] {
                if !matches!(conn.canonical_root_key(&dir.path().join(suffix)),
                    Err(reason) if reason.0 == missing)
                {
                    return Ok(false);
                }
            }
            let valid = conn.canonical_root_key(&existing.join(".."));
            Ok(matches!(valid, Ok(Some(_))) && valid == conn.canonical_root_key(dir.path()))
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
            let symlink_escape_ok =
                check_unix_symlink_escapes(dir.path(), outside.path(), &secret, &root)?;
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
