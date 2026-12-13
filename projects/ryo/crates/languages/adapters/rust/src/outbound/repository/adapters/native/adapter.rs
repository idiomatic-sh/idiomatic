//! The repository port, implemented with the files of the machine: paths are relative to the root the adapter was built for. The
//! file system's own paths stop here: what leaves is a path from the root, or that a place lies outside it.

use crate::outbound::repository::types::{Entries, Looks};
use std::path::{Component, Path, PathBuf};

use super::constants::VERBATIM;
use super::schemas::{entry_of, text_of_file};
use crate::domain::paths::constants::SEPARATOR;
use crate::domain::paths::types::EntryName;
use crate::domain::paths::types::FileText;
use crate::domain::paths::types::Height;
use crate::domain::paths::types::Look;
use crate::domain::paths::types::Placement;
use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::WrittenPath;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use ryo_language::RootPath;

/// The `native` repository adapter.
#[derive(Debug)]
pub(crate) struct RepositoryNativeAdapter<I> {
    /// Kit chosen by the provider composition root.
    instruments: I,
    /// The root of the repository, as the run names it.
    root: RootPath,
}

impl<I> RepositoryNativeAdapter<I> {
    /// The adapter over the files below `root`.
    #[must_use = "discarding the returned value drops computed data"]
    pub(crate) const fn new(instruments: I, root: RootPath) -> Self {
        Self { instruments, root }
    }

    /// `path` placed under the root, where `path` is relative and may be empty.
    fn placed_under(&self, path: &RepoPath) -> PathBuf {
        Path::new(self.root.as_ref()).join(&*path.0)
    }

    /// The root as the file system names it from the top, or as the run names it when it cannot say.
    fn absolute(&self) -> PathBuf {
        let root: &str = self.root.as_ref();
        std::fs::canonicalize(root).map_or_else(|_| PathBuf::from(root), plain)
    }

    /// `directory` as the file system names it from the top, or placed under the root when it cannot say.
    fn start(&self, directory: &RepoPath) -> PathBuf {
        std::fs::canonicalize(self.placed_under(directory))
            .map_or_else(|_| self.placed_under(directory), plain)
    }
}

/// `path` without Windows' verbatim prefix (`\\?\C:\...` to `C:\...`), which `canonicalize` gives there: beneath a verbatim
/// prefix `/` is no separator, so a written path joined to it would name no file. As it is on every other platform.
fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows)
        && let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(VERBATIM))
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(rest);
    }
    path
}

/// Lexically normalizes `path` by removing `.` and folding `..` without touching the filesystem.
fn normalize_lexical(path: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    let mut normal_depth = 0_usize;
    let mut rooted = false;
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => {
                normalized.push(prefix.as_os_str());
            }
            Component::RootDir => {
                rooted = true;
                normalized.push(component.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if normal_depth > 0 {
                    let _popped = normalized.pop();
                    normal_depth -= 1;
                } else if !rooted {
                    return None;
                } else {
                    // Already at filesystem root; `..` above `/` stays at `/`.
                }
            }
            Component::Normal(part) => {
                normalized.push(part);
                normal_depth += 1;
            }
        }
    }
    Some(normalized)
}

/// The text of the file at `path`, when it is there and is text.
fn read(path: &Path) -> Section<FileText> {
    // The port answers a file it cannot read, and one that is not text, as absent, as its contract says.
    match std::fs::read(path) {
        Ok(bytes) => text_of_file(ryo_language::Bytes::from(bytes)).unwrap_or(Section::Absent),
        Err(_) => Section::Absent,
    }
}

impl<I: ryo_language::Instruments> RepositoryOutboundPort for RepositoryNativeAdapter<I> {
    fn text(&self, path: &RepoPath) -> Section<FileText> {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RepositoryNativeAdapter.text)
            )),
            || read(&self.placed_under(path)),
        )
    }

    fn entries(&self, directory: &RepoPath) -> Entries {
        let Ok(listing) = std::fs::read_dir(self.placed_under(directory)) else {
            return Entries(Vec::new());
        };
        Entries(
            listing
                // An entry the system cannot list, or whose name is not text, is not in the listing, as the port's contract says.
                .filter_map(|listed| {
                    let Ok(entry) = listed else {
                        return None;
                    };
                    let Ok(each) = entry_of(entry) else {
                        return None;
                    };
                    Some(each)
                })
                .collect(),
        )
    }

    fn above(&self, directory: &RepoPath, name: &EntryName) -> Looks {
        Looks(
            self.start(directory)
                .ancestors()
                .zip(0_u32..)
                .map(|(each, height)| Look {
                    height: Height(height),
                    text: read(&each.join(&*name.0)),
                })
                .collect(),
        )
    }

    fn placed(&self, directory: &RepoPath, height: Height, written: &WrittenPath) -> Placement {
        let start = self.start(directory);
        let Some(base) = start
            .ancestors()
            .nth(usize::try_from(height.0).unwrap_or(usize::MAX))
        else {
            return Placement::Outside;
        };
        let Some(resolved) = normalize_lexical(&base.join(&*written.0)) else {
            return Placement::Outside;
        };
        let Some(root) = normalize_lexical(&self.absolute()) else {
            return Placement::Outside;
        };
        resolved
            .strip_prefix(&root)
            .map_or(Placement::Outside, |inside| {
                // Joined by `/` on every platform: a repository path is the same record everywhere.
                Placement::Inside(RepoPath(
                    inside
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join(SEPARATOR)
                        .into(),
                ))
            })
    }
}
