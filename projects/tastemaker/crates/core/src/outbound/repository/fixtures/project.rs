//! A scratch directory the `repository` fake makes: a repository of its own, forgotten when it is dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::interface::Repository;
use crate::outbound::repository::types::{Presence, RepoPaths, Walk};
use tastemaker_values::domain::files::types::{FileText, MachinePath, Stamp};
use tastemaker_values::domain::paths::service::containment;
use tastemaker_values::domain::paths::types::{Containment, RepoPath};

/// Computes stamps for `paths` over `files`.
pub(super) fn stamps_of(
    files: &BTreeMap<RepoPath, FileText>,
    paths: &[RepoPath],
) -> tastemaker_values::domain::files::types::Stamps {
    let found = paths
        .iter()
        .map(|path| {
            let len = files.get(path).map_or_else(
                || {
                    files
                        .keys()
                        .filter(|file| {
                            containment(file, path) == Containment::Inside && *file != path
                        })
                        .count()
                },
                |text| text.0.len(),
            );
            Stamp {
                size: tastemaker_values::domain::files::types::FileSize(
                    u64::try_from(len).unwrap_or(u64::MAX),
                ),
                modified: tastemaker_values::domain::files::types::ModifiedTime(0),
            }
        })
        .collect();
    tastemaker_values::domain::files::types::Stamps(found)
}

/// Finds the workspace relative to `scratch` starting from `below`, enforcing `.git` vs `tastemaker.toml` precedence.
pub(super) fn find_in_scratch(
    start: &MachinePath,
    scratch: &MachinePath,
    below: String,
    files: &BTreeMap<RepoPath, FileText>,
    dirs: &BTreeSet<RepoPath>,
) -> Result<RepoPath, RepositoryError> {
    let has_entry = |dir: &str, name: &str| {
        let candidate = RepoPath(if dir.is_empty() {
            name.into()
        } else {
            format!("{dir}/{name}").into()
        });
        files
            .keys()
            .any(|file| containment(file, &candidate) == Containment::Inside)
            || dirs.contains(&candidate)
    };
    let (mut workspace, mut directory, mut has_git) = (None, below, false);
    loop {
        if workspace.is_none() && has_entry(&directory, "tastemaker.toml") {
            workspace = Some(directory.clone());
        }
        if has_entry(&directory, ".git") {
            has_git = true;
            break;
        }
        match directory.rsplit_once('/') {
            Some((above, _)) => directory = above.to_owned(),
            None if directory.is_empty() => break,
            None => directory = String::new(),
        }
    }
    let Some(workspace) = workspace else {
        return Err(RepositoryError::NoWorkspace {
            start: start.0.to_string(),
        });
    };
    if !has_git {
        let path = if workspace.is_empty() {
            scratch.0.to_string()
        } else {
            format!("{}/{workspace}", scratch.0)
        };
        return Err(RepositoryError::NoRepository { workspace: path });
    }
    Ok(RepoPath(workspace.into()))
}

/// A scratch directory of the fake, bound to its root: its files are forgotten when it is dropped.
#[derive(Debug)]
pub struct ProjectFake {
    /// The fake, bound to the scratch directory.
    pub repository: Box<dyn Repository>,
    /// The files of every scratch directory the fake holds, by directory: this one's are forgotten on drop.
    pub scratches: Arc<Mutex<BTreeMap<MachinePath, BTreeMap<RepoPath, FileText>>>>,
    /// The directories created by writes, by root: this scratch's are forgotten on drop.
    pub directories: Arc<Mutex<BTreeMap<MachinePath, BTreeSet<RepoPath>>>>,
    /// The scratch directory.
    pub root: MachinePath,
}

impl Repository for ProjectFake {
    fn root(&self) -> &MachinePath {
        self.repository.root()
    }

    fn list(&self, under: &RepoPath) -> Result<RepoPaths, RepositoryError> {
        self.repository.list(under)
    }

    fn walk(&self, under: &RepoPath) -> Result<Walk, RepositoryError> {
        self.repository.walk(under)
    }

    fn read(&self, path: &RepoPath) -> Result<FileText, RepositoryError> {
        self.repository.read(path)
    }

    fn exists(&self, path: &RepoPath) -> Presence {
        self.repository.exists(path)
    }

    fn write(&self, path: &RepoPath, text: &FileText) -> Result<(), RepositoryError> {
        self.repository.write(path, text)
    }

    fn remove(&self, path: &RepoPath) -> Result<(), RepositoryError> {
        self.repository.remove(path)
    }

    fn stamps(
        &self,
        paths: &[RepoPath],
    ) -> Result<tastemaker_values::domain::files::types::Stamps, RepositoryError> {
        self.repository.stamps(paths)
    }
}

impl Drop for ProjectFake {
    fn drop(&mut self) {
        drop(
            self.scratches
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&self.root),
        );
        drop(
            self.directories
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&self.root),
        );
    }
}
