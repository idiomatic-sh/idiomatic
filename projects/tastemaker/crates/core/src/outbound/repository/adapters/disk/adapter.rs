//! The repository port, implemented over the disk: `ignore` walks it, `.gitignore` applying.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::constants::{GIT, NOT_UTF8, TASTEMAKER, VERBATIM, WORKSPACE_FILE};
use super::types::{PathState, RepositoryDiskProject, RepositoryDiskRepository};
use super::writer::{check_repo_path, inspect_path, symlink_refused, verify_contained, walk_tree};
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::interface::{FoundRepository, Repository, RepositoryPort};
use crate::outbound::repository::types::{Marker, Presence, RepoPaths, Walk};
use tastemaker_values::domain::files::types::{
    Declarer, DirectoryName, FileText, MachinePath, SkippedDirectories, SkippedDirectory, Stamp,
};
use tastemaker_values::domain::paths::service::normalize;
use tastemaker_values::domain::paths::types::{PathText, RepoPath};

/// The disk repository adapter, and the directory names the linked languages declare skipped, beside the ones Tastemaker always
/// skips.
#[derive(Debug)]
pub(crate) struct RepositoryDiskAdapter {
    /// The directories a walk never goes into, at any depth, from the linked languages.
    pub skipped: Vec<SkippedDirectory>,
    /// The store's directory, never walked: it is no file of the project.
    pub store: DirectoryName,
}

impl RepositoryDiskAdapter {
    /// The directory `root`, bound, walked as this adapter walks.
    fn bound(&self, root: MachinePath) -> RepositoryDiskRepository {
        RepositoryDiskRepository {
            root,
            skipped: self.skipped.clone(),
            store: self.store.clone(),
            workspace: RepoPath::default(),
            start: RepoPath::default(),
        }
    }
}

/// Where `path` is on disk, within `repository`.
fn location(repository: &MachinePath, path: &RepoPath) -> PathBuf {
    let root = Path::new(&*repository.0);
    if path.0.is_empty() {
        root.to_path_buf()
    } else {
        root.join(&*path.0)
    }
}

/// Whether `path` is on disk without following symbolic links: only `NotFound` is absent.
fn presence(path: &Path) -> Presence {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Presence::Absent,
        Ok(_) | Err(_) => Presence::Present,
    }
}

/// `path` without Windows' verbatim prefix (`\\?\C:\...` to `C:\...`), which `canonicalize` gives there: beneath a verbatim
/// prefix `/` is no separator, so a repository path joined to it would name no file. As it is on every other platform.
fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows)
        && let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(VERBATIM))
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(rest);
    }
    path
}

/// The nearest directory at or above `start` that holds `name`.
fn nearest(start: &Path, name: Marker<'_>) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|directory| presence(&directory.join(name.0)) == Presence::Present)
        .map(Path::to_path_buf)
}

/// Maps an I/O failure on `path` into `RepositoryError::Read`.
fn read_failed(path: &RepoPath, error: &std::io::Error) -> RepositoryError {
    RepositoryError::Read {
        path: path.0.to_string(),
        reason: error.to_string(),
    }
}

/// Maps an I/O failure on `path` into `RepositoryError::Write`.
fn write_failed(path: &RepoPath, error: &std::io::Error) -> RepositoryError {
    RepositoryError::Write {
        path: path.0.to_string(),
        reason: error.to_string(),
    }
}

impl RepositoryPort for RepositoryDiskAdapter {
    fn repository(&self, start: &MachinePath) -> Result<MachinePath, RepositoryError> {
        let resolved = std::fs::canonicalize(&*start.0)
            .map(plain)
            .map_err(|error| RepositoryError::Read {
                path: start.0.to_string(),
                reason: error.to_string(),
            })?;
        nearest(&resolved, Marker(GIT))
            .map(|repository| MachinePath(repository.display().to_string().into()))
            .ok_or_else(|| RepositoryError::NoRepository {
                workspace: resolved.display().to_string(),
            })
    }

    fn find(&self, start: &MachinePath) -> Result<Arc<dyn FoundRepository>, RepositoryError> {
        let start = std::fs::canonicalize(&*start.0)
            .map(plain)
            .map_err(|error| RepositoryError::Read {
                path: start.0.to_string(),
                reason: error.to_string(),
            })?;
        let no_workspace = || RepositoryError::NoWorkspace {
            start: start.display().to_string(),
        };
        let Some(repository) = nearest(&start, Marker(GIT)) else {
            let workspace = nearest(&start, Marker(WORKSPACE_FILE)).ok_or_else(no_workspace)?;
            return Err(RepositoryError::NoRepository {
                workspace: workspace.display().to_string(),
            });
        };
        let workspace = start
            .ancestors()
            .take_while(|directory| directory.starts_with(&repository))
            .find(|directory| presence(&directory.join(WORKSPACE_FILE)) == Presence::Present)
            .map(Path::to_path_buf)
            .ok_or_else(no_workspace)?;
        let within = |path: &Path| {
            let rest = path
                .strip_prefix(&repository)
                .map_err(|error| RepositoryError::Read {
                    path: path.display().to_string(),
                    reason: error.to_string(),
                })?;
            let text = rest.to_str().ok_or_else(|| RepositoryError::Read {
                path: path.display().to_string(),
                reason: NOT_UTF8.to_owned(),
            })?;
            normalize(PathText(text)).map_err(|error| RepositoryError::Read {
                path: path.display().to_string(),
                reason: error.to_string(),
            })
        };
        let relative = within(&workspace)?;
        let start = within(&start)?;
        Ok(Arc::new(RepositoryDiskRepository {
            workspace: relative,
            start,
            ..self.bound(MachinePath(repository.display().to_string().into()))
        }))
    }

    fn open(&self, path: &MachinePath) -> Arc<dyn Repository> {
        Arc::new(self.bound(path.clone()))
    }

    fn skipped(&self) -> SkippedDirectories {
        let mut skipped: Vec<SkippedDirectory> = [GIT, &self.store.0]
            .into_iter()
            .map(|name| SkippedDirectory {
                name: DirectoryName(name.into()),
                by: vec![Declarer(TASTEMAKER.into())],
            })
            .collect();
        skipped.extend(self.skipped.iter().cloned());
        skipped.sort();
        SkippedDirectories(skipped)
    }

    fn project(&self, root: &MachinePath) -> Result<Box<dyn Repository>, RepositoryError> {
        let path = PathBuf::from(&*root.0);
        let refused = |error: std::io::Error| RepositoryError::Write {
            path: root.0.to_string(),
            reason: error.to_string(),
        };
        if let Some(above) = path.parent() {
            std::fs::create_dir_all(above).map_err(refused)?;
        }
        #[expect(
            clippy::create_dir,
            reason = "the directory is made new: one that is there is refused, which create_dir_all would accept"
        )]
        let made = std::fs::create_dir(&path);
        made.map_err(refused)?;
        Ok(Box::new(RepositoryDiskProject {
            repository: self.bound(root.clone()),
        }))
    }
}

impl FoundRepository for RepositoryDiskRepository {
    fn workspace(&self) -> &RepoPath {
        &self.workspace
    }

    fn start(&self) -> &RepoPath {
        &self.start
    }
}

impl Repository for RepositoryDiskRepository {
    fn root(&self) -> &MachinePath {
        &self.root
    }

    fn walk(&self, under: &RepoPath) -> Result<Walk, RepositoryError> {
        let root = Path::new(&*self.root.0);
        let start = location(&self.root, under);
        match inspect_path(root, under) {
            Ok(PathState::Missing { .. }) => return Ok(Walk::default()),
            Ok(PathState::AncestorSymlink | PathState::LeafSymlink) => {
                return Err(read_failed(under, &symlink_refused()));
            }
            Ok(PathState::Existing(_)) => {
                verify_contained(root, &start).map_err(|error| read_failed(under, &error))?;
            }
            Err(error) => return Err(read_failed(under, &error)),
        }
        walk_tree(root, &start, self.skipped.clone(), self.store.clone())
    }

    fn list(&self, under: &RepoPath) -> Result<RepoPaths, RepositoryError> {
        self.walk(under).map(|walk| RepoPaths(walk.files))
    }

    fn read(&self, path: &RepoPath) -> Result<FileText, RepositoryError> {
        let root = Path::new(&*self.root.0);
        let target = location(&self.root, path);
        match inspect_path(root, path) {
            Ok(PathState::AncestorSymlink | PathState::LeafSymlink) => {
                return Err(read_failed(path, &symlink_refused()));
            }
            Ok(PathState::Missing { error, .. }) | Err(error) => {
                return Err(read_failed(path, &error));
            }
            Ok(PathState::Existing(_)) => {
                verify_contained(root, &target).map_err(|error| read_failed(path, &error))?;
            }
        }
        std::fs::read_to_string(&target)
            .map(|text| FileText(text.into()))
            .map_err(|error| read_failed(path, &error))
    }

    fn exists(&self, path: &RepoPath) -> Presence {
        if check_repo_path(path).is_err() {
            return Presence::Absent;
        }
        match inspect_path(Path::new(&*self.root.0), path) {
            Ok(PathState::AncestorSymlink | PathState::Missing { .. }) => Presence::Absent,
            Ok(PathState::LeafSymlink | PathState::Existing(_)) | Err(_) => Presence::Present,
        }
    }

    fn write(&self, path: &RepoPath, text: &FileText) -> Result<(), RepositoryError> {
        let root = Path::new(&*self.root.0);
        let target = location(&self.root, path);
        match inspect_path(root, path) {
            Ok(PathState::AncestorSymlink | PathState::LeafSymlink) => {
                return Err(write_failed(path, &symlink_refused()));
            }
            Ok(PathState::Existing(_)) => {
                verify_contained(root, &target).map_err(|error| write_failed(path, &error))?;
            }
            Ok(PathState::Missing { deepest, .. }) => {
                verify_contained(root, &deepest).map_err(|error| write_failed(path, &error))?;
            }
            Err(error) => return Err(write_failed(path, &error)),
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| write_failed(path, &error))?;
        }
        std::fs::write(&target, &*text.0).map_err(|error| write_failed(path, &error))
    }

    fn remove(&self, path: &RepoPath) -> Result<(), RepositoryError> {
        let root = Path::new(&*self.root.0);
        let target = location(&self.root, path);
        let removed = match inspect_path(root, path) {
            Ok(PathState::AncestorSymlink) => return Err(write_failed(path, &symlink_refused())),
            Ok(PathState::LeafSymlink) => {
                if let Some(parent) = target.parent() {
                    verify_contained(root, parent).map_err(|error| write_failed(path, &error))?;
                }
                std::fs::remove_file(&target)
            }
            Ok(PathState::Existing(meta)) => {
                verify_contained(root, &target).map_err(|error| write_failed(path, &error))?;
                if meta.is_dir() {
                    std::fs::remove_dir(&target)
                } else {
                    std::fs::remove_file(&target)
                }
            }
            Ok(PathState::Missing { error, .. }) | Err(error) => Err(error),
        };
        removed.map_err(|error| write_failed(path, &error))
    }

    fn stamps(
        &self,
        paths: &[RepoPath],
    ) -> Result<tastemaker_values::domain::files::types::Stamps, RepositoryError> {
        let root = Path::new(&*self.root.0);
        let mut found = Vec::with_capacity(paths.len());
        for path in paths {
            let stamp = match inspect_path(root, path) {
                Ok(PathState::AncestorSymlink) => {
                    return Err(read_failed(path, &symlink_refused()));
                }
                Ok(PathState::LeafSymlink | PathState::Missing { .. }) => Stamp::default(),
                Err(error) => return Err(read_failed(path, &error)),
                Ok(PathState::Existing(meta)) => {
                    let modified = meta.modified().map_err(|error| read_failed(path, &error))?;
                    match modified.duration_since(std::time::UNIX_EPOCH) {
                        Ok(duration) => Stamp {
                            size: tastemaker_values::domain::files::types::FileSize(meta.len()),
                            modified: tastemaker_values::domain::files::types::ModifiedTime(
                                u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX),
                            ),
                        },
                        Err(_) => Stamp::default(),
                    }
                }
            };
            found.push(stamp);
        }
        Ok(tastemaker_values::domain::files::types::Stamps(found))
    }
}

impl Repository for RepositoryDiskProject {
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
