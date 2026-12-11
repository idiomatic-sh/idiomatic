//! The packages port, implemented over local directories: a dependency's `path` is read from the file that names it.

use std::path::{Component, Path, PathBuf};

use super::constants::{
    CURRENT, ESCAPES_ROOT, GIT, HELD, HELD_PACKAGES, MISSING, PARENT, REGISTRY, SEPARATOR,
    SEPARATOR_TEXT,
};
use super::types::{ContainedPath, HeldPackages};
use super::writer::{contained, listed, validate_relative};
use crate::outbound::packages::errors::PackagesError;
use crate::outbound::packages::interface::PackagesPort;
use crate::outbound::packages::types::{HeldFiles, Located, PackageFile};
use tastemaker_values::domain::files::types::{FileText, Stamp};
use tastemaker_values::domain::packages::types::{
    Dependency, PackageRoot, PackageSource, SourcePath, VersionText,
};
use tastemaker_values::domain::paths::types::PathText;

/// The path packages adapter, and the packages the run made that it holds in memory, by the directory each is read at.
#[derive(Debug, Default)]
pub(crate) struct PackagesPathAdapter {
    /// The packages held in memory, by their directory.
    pub held: HeldPackages,
    /// How many packages it has held, so each is read at a directory of its own.
    pub made: std::sync::atomic::AtomicU64,
}

impl PackagesPathAdapter {
    /// What `f` makes of the package held at `directory`; none when no package is held there, so the disk answers.
    fn with_held<T>(
        &self,
        directory: &PackageRoot,
        reading: impl FnOnce(&HeldFiles) -> T,
    ) -> Option<T> {
        self.held
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(directory)
            .map(reading)
    }
}

/// The paths of the files of `held` beneath `within`, each relative to it.
fn held_beneath<'a>(
    held: &'a HeldFiles,
    within: &'a PackageFile,
) -> impl Iterator<Item = PathText<'a>> {
    held.0.keys().filter_map(move |file| {
        if within.0.is_empty() {
            Some(PathText(&file.0))
        } else {
            file.0
                .strip_prefix(&*within.0)
                .and_then(|rest| rest.strip_prefix(SEPARATOR))
                .map(PathText)
        }
    })
}

/// `base/child` with `.` and `..` folded lexically, a leading `..` kept.
fn lexical(base: &SourcePath, child: &SourcePath) -> SourcePath {
    let mut parts: Vec<&str> = Vec::new();
    for part in base.0.split(SEPARATOR).chain(child.0.split(SEPARATOR)) {
        if part.is_empty() || part == CURRENT {
            continue;
        }
        if part == PARENT && parts.last().is_some_and(|last| *last != PARENT) {
            let _: Option<&str> = parts.pop();
        } else {
            parts.push(part);
        }
    }
    SourcePath(parts.join(SEPARATOR_TEXT).into())
}

/// `path` with `.` and `..` folded, without reading the disk.
fn folded(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                // `..` above the root stays at the root.
                let _at_root = out.pop();
            }
            Component::CurDir => {}
            other @ (Component::Prefix(_) | Component::RootDir | Component::Normal(_)) => {
                out.push(other.as_os_str());
            }
        }
    }
    out
}

impl PackagesPort for PackagesPathAdapter {
    fn locate(
        &self,
        dependency: &Dependency,
        from: &PackageRoot,
        base: &SourcePath,
    ) -> Result<Located, PackagesError> {
        let path = match &dependency.source {
            PackageSource::Path(path) => path,
            PackageSource::Git(_) => {
                return Err(PackagesError::Unsupported {
                    package: dependency.package.0.to_string(),
                    source_kind: GIT.to_owned(),
                });
            }
            PackageSource::Registry => {
                return Err(PackagesError::Unsupported {
                    package: dependency.package.0.to_string(),
                    source_kind: REGISTRY.to_owned(),
                });
            }
        };
        // A held package's directory is a name, not a place: joined by `/` on every platform, as the run holds it, while
        // a directory on the disk is joined as the machine joins paths.
        let directory = if path.0.starts_with(HELD) {
            [
                SEPARATOR_TEXT,
                &*lexical(&SourcePath(Box::default()), path).0,
            ]
            .concat()
        } else if from.0.starts_with(HELD) && !Path::new(&*path.0).has_root() {
            [
                SEPARATOR_TEXT,
                &*lexical(&SourcePath(from.0.clone()), path).0,
            ]
            .concat()
        } else {
            folded(&Path::new(&*from.0).join(&*path.0))
                .display()
                .to_string()
        };
        let held = self
            .with_held(&PackageRoot(directory.as_str().into()), |_| ())
            .is_some();
        if !held && !Path::new(&directory).is_dir() {
            return Err(PackagesError::Missing {
                package: dependency.package.0.to_string(),
                path: directory,
            });
        }
        let written = lexical(base, path).0;
        Ok(Located {
            directory: PackageRoot(directory.into()),
            pin: PackageSource::Path(SourcePath(written.clone())),
            base: SourcePath(written),
        })
    }

    fn read(&self, directory: &PackageRoot, file: &PackageFile) -> Result<FileText, PackagesError> {
        validate_relative(file)?;
        let path = Path::new(&*directory.0).join(&*file.0);
        if let Some(held) = self.with_held(directory, |held| held.0.get(file).cloned()) {
            return held.ok_or_else(|| PackagesError::Read {
                path: path.display().to_string(),
                reason: MISSING.to_owned(),
            });
        }
        let Some(ContainedPath {
            target: resolved, ..
        }) = contained(directory, file)?
        else {
            return Err(PackagesError::Read {
                path: path.display().to_string(),
                reason: std::io::Error::from(std::io::ErrorKind::NotFound).to_string(),
            });
        };
        std::fs::read_to_string(&resolved)
            .map(|text| FileText(text.into()))
            .map_err(|error| PackagesError::Read {
                path: path.display().to_string(),
                reason: error.to_string(),
            })
    }

    fn offers(&self, directory: &PackageRoot, file: &PackageFile) -> Result<(), PackagesError> {
        validate_relative(file)?;
        if self.with_held(directory, |_| ()).is_some() {
            return self.read(directory, file).map(drop);
        }
        let path = Path::new(&*directory.0).join(&*file.0);
        let Some(ContainedPath {
            target: resolved, ..
        }) = contained(directory, file)?
        else {
            return Err(PackagesError::Read {
                path: path.display().to_string(),
                reason: std::io::Error::from(std::io::ErrorKind::NotFound).to_string(),
            });
        };
        std::fs::File::open(&resolved)
            .and_then(|opened| opened.metadata())
            .and_then(|metadata| {
                if metadata.is_file() {
                    Ok(())
                } else {
                    Err(std::io::Error::from(std::io::ErrorKind::IsADirectory))
                }
            })
            .map_err(|error| PackagesError::Read {
                path: path.display().to_string(),
                reason: error.to_string(),
            })
    }

    fn versions(
        &self,
        directory: &PackageRoot,
        within: &PackageFile,
    ) -> Result<crate::outbound::packages::types::Versions, PackagesError> {
        validate_relative(within)?;
        // A held package's versions are the directories its files are in, right beneath `within`.
        if let Some(found) = self.with_held(directory, |held| {
            held_beneath(held, within)
                .filter_map(|rest| rest.0.split_once(SEPARATOR).map(|(name, _)| name))
                .map(|name| VersionText(name.into()))
                .collect::<std::collections::BTreeSet<_>>()
        }) {
            return Ok(crate::outbound::packages::types::Versions(
                found.into_iter().collect(),
            ));
        }
        let Some(ContainedPath {
            target: resolved, ..
        }) = contained(directory, within)?
        else {
            return Ok(crate::outbound::packages::types::Versions(Vec::new()));
        };
        let mut found = Vec::new();
        for entry in listed(&resolved)? {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                found.push(VersionText(entry.file_name().to_string_lossy().into()));
            }
        }
        found.sort();
        Ok(crate::outbound::packages::types::Versions(found))
    }

    fn files(
        &self,
        directory: &PackageRoot,
        within: &PackageFile,
    ) -> Result<crate::outbound::packages::types::PackageFiles, PackagesError> {
        validate_relative(within)?;
        if let Some(found) = self.with_held(directory, |held| {
            held_beneath(held, within)
                .map(|rest| PackageFile(rest.0.into()))
                .collect::<Vec<_>>()
        }) {
            return Ok(crate::outbound::packages::types::PackageFiles(found));
        }
        let Some(ContainedPath {
            root: canonical_root,
            target: root,
        }) = contained(directory, within)?
        else {
            return Ok(crate::outbound::packages::types::PackageFiles(Vec::new()));
        };
        let mut found = Vec::new();
        let mut pending = vec![(root, String::new())];
        while let Some((current, prefix)) = pending.pop() {
            for entry in listed(&current)? {
                let name = entry.file_name().to_string_lossy().into_owned();
                let relative = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}{SEPARATOR_TEXT}{name}")
                };
                if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                    let entry_path = entry.path();
                    let target = std::fs::canonicalize(&entry_path).map_err(|error| {
                        PackagesError::Read {
                            path: entry_path.display().to_string(),
                            reason: error.to_string(),
                        }
                    })?;
                    if !target.starts_with(&canonical_root) {
                        return Err(PackagesError::Read {
                            path: entry_path.display().to_string(),
                            reason: ESCAPES_ROOT.to_owned(),
                        });
                    }
                    if target.is_file() {
                        found.push(PackageFile(relative.into()));
                    }
                } else if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    pending.push((entry.path(), relative));
                } else {
                    found.push(PackageFile(relative.into()));
                }
            }
        }
        found.sort();
        Ok(crate::outbound::packages::types::PackageFiles(found))
    }

    fn stamps(
        &self,
        files: &[crate::outbound::packages::types::PackagedFile],
    ) -> tastemaker_values::domain::files::types::Stamps {
        let found: Vec<Stamp> = {
            files
                .iter()
                .map(|packaged| {
                    // A held file is as long as its text, and was never written.
                    if let Some(held) = self.with_held(&packaged.directory, |held| {
                        held.0.get(&packaged.file).map(|text| Stamp {
                            size: tastemaker_values::domain::files::types::FileSize(
                                u64::try_from(text.0.len()).unwrap_or(u64::MAX),
                            ),
                            modified: tastemaker_values::domain::files::types::ModifiedTime(0),
                        })
                    }) {
                        return held.unwrap_or_default();
                    }
                    let Ok(Some(ContainedPath {
                        target: resolved, ..
                    })) = contained(&packaged.directory, &packaged.file)
                    else {
                        return Stamp::default();
                    };
                    let stamped = std::fs::metadata(&resolved).and_then(|meta| {
                        let modified = meta
                            .modified()?
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_err(std::io::Error::other)?
                            .as_nanos();
                        Ok(Stamp {
                            size: tastemaker_values::domain::files::types::FileSize(meta.len()),
                            modified: tastemaker_values::domain::files::types::ModifiedTime(
                                u64::try_from(modified).unwrap_or(u64::MAX),
                            ),
                        })
                    });
                    // A file whose size or time cannot be read has no stamp, and is read again.
                    stamped.unwrap_or_default()
                })
                .collect()
        };
        tastemaker_values::domain::files::types::Stamps(found)
    }

    fn hold(&self, files: HeldFiles) -> PackageRoot {
        let mut held = self
            .held
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // The number is taken under the lock, so holds insert in the order of their numbers whatever the threads do: a number taken
        // before the lock could be inserted after the `HELD_PACKAGES` that follow it, and never let go.
        let number = self.made.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let directory = PackageRoot(format!("{HELD}{number}").into());
        drop(held.insert(directory.clone(), files));
        // The numbers are taken in order, so the one held longest is the one `HELD_PACKAGES` numbers back: the directories'
        // text does not sort by number.
        if let Some(oldest) = number.checked_sub(u64::try_from(HELD_PACKAGES).unwrap_or(u64::MAX)) {
            drop(held.remove(&PackageRoot(format!("{HELD}{oldest}").into())));
        }
        directory
    }
}
