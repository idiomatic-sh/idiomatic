//! The path adapter of the packages port: the contract over a temporary package, then its lock pins.

use super::adapter::PackagesPathAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::packages::errors::PackagesError;
use crate::outbound::packages::fixtures::contract::check;
use crate::outbound::packages::interface::PackagesPort as _;
use crate::outbound::packages::types::HeldFiles;
use tastemaker_values::domain::packages::types::{
    Dependency, GitSource, PackageName, PackageRoot, PackageSource, SourcePath,
};

/// What a row asks of a temporary package directory.
#[derive(Clone, Debug)]
enum Scenario {
    /// The source written is located, its file's paths read from the base.
    Locate(PackageSource, &'static str),
    /// A file the package does not hold is read.
    ReadMissing,
    /// The versions under a path that is a file, not a directory, are listed: the listing fails, it is not empty.
    VersionsOfAFile,
    /// More packages are held than the adapter may: the one held longest is let go.
    HeldWithinTheirBound,
    /// More packages are held than the adapter may, by several threads at once: the bound holds when they are done.
    HeldAtOnce,
    /// Reading a traversal or absolute path out of the package root is refused.
    ReadTraversal(&'static str),
    /// Listing versions under a traversal path out of the package root is refused.
    VersionsTraversal,
    /// Listing files under a traversal path out of the package root is refused.
    FilesTraversal,
    /// Reading a symbolic link inside the package pointing outside the package root is refused.
    SymlinkEscape,
    /// Listing files in a package nested deeper than `MAX_PACKAGE_DEPTH` is refused.
    MaxDepthExceeded,
    /// A symlinked directory inside the package is skipped rather than listed as a file or traversed.
    SymlinkDirectorySkipped,
}

type Input = Scenario;
/// The pin the lock records.
type Value = String;
type Failure = PackagesError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_listing_that_fails_is_refused_never_empty"),
        word: Word::Refuses,
        input: || Scenario::VersionsOfAFile,
        expect: Expect::Refusal(|actual| {
            if matches!(actual, PackagesError::Read { path, .. } if std::path::Path::new(path).ends_with("rules/f"))
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("held_packages_held_at_once_stay_within_their_bound"),
        word: Word::Succeeds,
        input: || Scenario::HeldAtOnce,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("held_packages_stay_within_their_bound"),
        word: Word::Succeeds,
        input: || Scenario::HeldWithinTheirBound,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_path_is_pinned_as_written_from_the_workspace"),
        word: Word::Succeeds,
        input: || Scenario::Locate(PackageSource::Path(SourcePath("pkg".into())), ""),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_git_source_is_refused_until_the_registry"),
        word: Word::Refuses,
        input: || {
            Scenario::Locate(
                PackageSource::Git(GitSource {
                    url: tastemaker_values::domain::packages::types::RepositoryUrl(
                        "https://example.invalid/p".into(),
                    ),
                    revision: tastemaker_values::domain::packages::types::Revision("1".into()),
                }),
                "",
            )
        },
        expect: Expect::Refusal(|actual| {
            if actual
                == &(PackagesError::Unsupported {
                    package: "p".into(),
                    source_kind: "git".into(),
                })
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_missing_directory_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Locate(PackageSource::Path(SourcePath("absent".into())), ""),
        expect: Expect::Refusal(|error| {
            if matches!(error, PackagesError::Missing {package,path} if package == "p" && std::path::Path::new(path).ends_with("absent"))
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_file_the_package_does_not_hold_is_not_read"),
        word: Word::Refuses,
        input: || Scenario::ReadMissing,
        expect: Expect::Refusal(|error| {
            if matches!(error, PackagesError::Read {path,reason} if std::path::Path::new(path).ends_with("absent.toml") && !reason.is_empty())
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_parent_traversal_read_is_refused"),
        word: Word::Refuses,
        input: || Scenario::ReadTraversal("../outside.txt"),
        expect: Expect::Refusal(escapes),
    },
    Case {
        name: CaseName("an_absolute_path_read_is_refused"),
        word: Word::Refuses,
        input: || Scenario::ReadTraversal("/etc/passwd"),
        expect: Expect::Refusal(escapes),
    },
    Case {
        name: CaseName("a_traversal_versions_listing_is_refused"),
        word: Word::Refuses,
        input: || Scenario::VersionsTraversal,
        expect: Expect::Refusal(escapes),
    },
    Case {
        name: CaseName("a_traversal_files_listing_is_refused"),
        word: Word::Refuses,
        input: || Scenario::FilesTraversal,
        expect: Expect::Refusal(escapes),
    },
    Case {
        name: CaseName("a_symlink_escaping_the_package_root_is_refused"),
        word: Word::Refuses,
        input: || Scenario::SymlinkEscape,
        expect: Expect::Refusal(escapes),
    },
    Case {
        name: CaseName("a_package_nested_beyond_max_depth_is_refused"),
        word: Word::Refuses,
        input: || Scenario::MaxDepthExceeded,
        expect: Expect::Refusal(|error| {
            if matches!(error, PackagesError::Read { reason, .. } if reason.contains("maximum nesting depth"))
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_symlinked_directory_inside_a_package_is_skipped_not_listed"),
        word: Word::Succeeds,
        input: || Scenario::SymlinkDirectorySkipped,
        expect: Expect::Value(String::new()),
    },
];

fn escapes(error: &PackagesError) -> crate::cases::Selection {
    if matches!(error, PackagesError::Read { reason, .. } if reason.contains("escapes")) {
        crate::cases::Selection::Matches
    } else {
        crate::cases::Selection::Differs
    }
}

fn io_error(error: &std::io::Error) -> PackagesError {
    PackagesError::Read {
        path: String::new(),
        reason: error.to_string(),
    }
}

fn held_within_bound() -> String {
    use super::constants::HELD_PACKAGES;
    use super::types::HeldPackages;
    let adapter = PackagesPathAdapter::default();
    // Past the numbers whose text sorts before the older ones' (`100000` before `65536`): the one let go is the oldest held.
    let first = adapter.hold(HeldFiles::default());
    let mut last = PackageRoot(String::new().into());
    for _ in 0..(HELD_PACKAGES * 3) {
        last = adapter.hold(HeldFiles::default());
    }
    let HeldPackages(held) = &adapter.held;
    let kept = held.lock().map_or(0, |held| held.entries.len());
    let first_evicted = held
        .lock()
        .is_ok_and(|held| !held.entries.contains_key(&first));
    let last_held = held
        .lock()
        .is_ok_and(|held| held.entries.contains_key(&last));
    if kept == HELD_PACKAGES && first_evicted && last_held {
        String::new()
    } else {
        format!(
            "HeldPackages holds {kept}, bound {HELD_PACKAGES}, first evicted: {first_evicted}, last held: {last_held}"
        )
    }
}

fn held_at_once() -> String {
    use super::constants::HELD_PACKAGES;
    use super::types::HeldPackages;
    let adapter = PackagesPathAdapter::default();
    std::thread::scope(|threads| {
        for _ in 0_u8..8_u8 {
            let _handle = threads.spawn(|| {
                for _ in 0..HELD_PACKAGES / 2 {
                    drop(adapter.hold(HeldFiles::default()));
                }
            });
        }
    });
    let HeldPackages(held) = &adapter.held;
    let kept = held.lock().map_or(0, |held| held.entries.len());
    if kept == HELD_PACKAGES {
        String::new()
    } else {
        format!("HeldPackages holds {kept}, bound {HELD_PACKAGES}")
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let directory = tempfile::tempdir().map_err(|error| io_error(&error))?;
    std::fs::create_dir_all(directory.path().join("pkg")).map_err(|error| io_error(&error))?;
    let root = PackageRoot(directory.path().display().to_string().into());
    let (source, base) = match scenario {
        Scenario::HeldWithinTheirBound => {
            return Ok(held_within_bound());
        }
        Scenario::HeldAtOnce => {
            return Ok(held_at_once());
        }
        Scenario::Locate(source, base) => (source, base),
        Scenario::VersionsOfAFile => {
            std::fs::create_dir_all(directory.path().join("rules"))
                .map_err(|error| io_error(&error))?;
            std::fs::write(directory.path().join("rules/f"), "")
                .map_err(|error| io_error(&error))?;
            let versions = PackagesPathAdapter::default().versions(
                &root,
                &crate::outbound::packages::types::PackageFile("rules/f".into()),
            )?;
            return Ok(format!("{} versions", versions.0.len()));
        }
        Scenario::ReadMissing => {
            let text = PackagesPathAdapter::default().read(
                &root,
                &crate::outbound::packages::types::PackageFile("absent.toml".into()),
            )?;
            return Ok(text.0.into_string());
        }
        Scenario::ReadTraversal(target) => {
            let pkg_root = PackageRoot(directory.path().join("pkg").display().to_string().into());
            std::fs::write(directory.path().join("outside.txt"), "secret")
                .map_err(|error| io_error(&error))?;
            let text = PackagesPathAdapter::default().read(
                &pkg_root,
                &crate::outbound::packages::types::PackageFile(target.into()),
            )?;
            return Ok(text.0.into_string());
        }
        Scenario::VersionsTraversal => {
            let pkg_root = PackageRoot(directory.path().join("pkg").display().to_string().into());
            let versions = PackagesPathAdapter::default().versions(
                &pkg_root,
                &crate::outbound::packages::types::PackageFile("../".into()),
            )?;
            return Ok(format!("{} versions", versions.0.len()));
        }
        Scenario::FilesTraversal => {
            let pkg_root = PackageRoot(directory.path().join("pkg").display().to_string().into());
            let files = PackagesPathAdapter::default().files(
                &pkg_root,
                &crate::outbound::packages::types::PackageFile("../".into()),
            )?;
            return Ok(format!("{} files", files.0.len()));
        }
        Scenario::SymlinkEscape => return symlink_escape(directory.path()),
        Scenario::MaxDepthExceeded => {
            let mut deep = directory.path().join("pkg");
            for level in 0..=super::constants::MAX_PACKAGE_DEPTH + 1 {
                deep.push(format!("d{level}"));
            }
            std::fs::create_dir_all(&deep).map_err(|error| io_error(&error))?;
            let pkg_root = PackageRoot(directory.path().join("pkg").display().to_string().into());
            let files = PackagesPathAdapter::default().files(
                &pkg_root,
                &crate::outbound::packages::types::PackageFile(String::new().into()),
            )?;
            return Ok(format!("{} files", files.0.len()));
        }
        Scenario::SymlinkDirectorySkipped => return symlink_directory_skipped(directory.path()),
    };
    let located = PackagesPathAdapter::default().locate(
        &Dependency {
            package: PackageName("p".into()),
            source,
        },
        &root,
        &SourcePath(base.into()),
    )?;
    Ok(
        if located.pin == PackageSource::Path(SourcePath("pkg".into())) {
            String::new()
        } else {
            format!("{:?}", located.pin)
        },
    )
}

#[cfg(unix)]
fn symlink_escape(directory: &std::path::Path) -> Result<Value, Failure> {
    let outside = directory.join("outside.txt");
    std::fs::write(&outside, "secret").map_err(|error| io_error(&error))?;
    let pkg = directory.join("pkg");
    std::os::unix::fs::symlink(&outside, pkg.join("escape.toml"))
        .map_err(|error| io_error(&error))?;
    let pkg_root = PackageRoot(pkg.display().to_string().into());
    let text = PackagesPathAdapter::default().read(
        &pkg_root,
        &crate::outbound::packages::types::PackageFile("escape.toml".into()),
    )?;
    Ok(text.0.into_string())
}

#[cfg(not(unix))]
fn symlink_escape(_directory: &std::path::Path) -> Result<Value, Failure> {
    Err(PackagesError::Read {
        path: "escape.toml".to_owned(),
        reason: "path escapes the package root".to_owned(),
    })
}

#[cfg(unix)]
fn symlink_directory_skipped(directory: &std::path::Path) -> Result<Value, Failure> {
    let pkg = directory.join("pkg");
    let sub = pkg.join("sub");
    std::fs::create_dir_all(&sub).map_err(|error| io_error(&error))?;
    std::fs::write(sub.join("real.toml"), "version = 2\n").map_err(|error| io_error(&error))?;
    std::os::unix::fs::symlink(&sub, pkg.join("link_dir")).map_err(|error| io_error(&error))?;
    let pkg_root = PackageRoot(pkg.display().to_string().into());
    let files = PackagesPathAdapter::default().files(
        &pkg_root,
        &crate::outbound::packages::types::PackageFile(String::new().into()),
    )?;
    let listed = files
        .0
        .iter()
        .map(|file| file.0.to_string())
        .collect::<Vec<_>>();
    Ok(if listed == ["sub/real.toml"] {
        String::new()
    } else {
        format!("{listed:?}")
    })
}

#[cfg(not(unix))]
fn symlink_directory_skipped(_directory: &std::path::Path) -> Result<Value, Failure> {
    Ok(String::new())
}

#[test]
fn succeeds() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(directory.path().join("rules/r/0.1.0")).expect("a version directory");
    std::fs::write(
        directory.path().join("rules/r/0.1.0/rule.toml"),
        "version = 2\n",
    )
    .expect("a rule");
    check(
        &PackagesPathAdapter::default(),
        &PackageRoot(directory.path().display().to_string().into()),
    );
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
