//! Contract for the `paths` domain concept.

use super::types::{
    Asked, Entry, EntryName, Height, Lying, ManifestSupply, Ownership, PathLinking, Relative,
    RepoPath, Section, Settlement,
};

/// Operations provided by the `paths` domain concept.
pub(crate) trait Paths {
    /// Reader of the request's project selection.
    type Selector<I: ryo_language::Instruments>: SelectProject;

    /// Bind the selector to the worker that will resolve projects.
    fn selector<I>(&self, instruments: I) -> Self::Selector<I>
    where
        I: ryo_language::Instruments;

    /// What a section holds, none when it is absent.
    fn present<T>(&self, section: Section<T>) -> Option<T>;

    /// The directory a path is in; the root for a path of the root.
    fn directory_of(&self, path: &RepoPath) -> RepoPath;

    /// The last part of a path.
    fn name_of(&self, path: &RepoPath) -> EntryName;

    /// `relative` placed under `directory`, with `.` and `..` resolved; nothing when it climbs out of the repository.
    fn join(&self, directory: &RepoPath, relative: &Relative) -> Option<RepoPath>;

    /// `relative` placed under `directory` as it is written: Cargo keeps a declared path of a target as it was declared, `..` and all.
    fn written(&self, directory: &RepoPath, relative: &Relative) -> RepoPath;

    /// The manifest in a directory.
    fn manifest_in(&self, directory: &RepoPath) -> RepoPath;

    /// Whether `path` is `directory` or lies below it.
    fn within(&self, path: &RepoPath, directory: &RepoPath) -> Lying;

    /// `file`'s name without its extension.
    fn stem(&self, file: &RepoPath) -> EntryName;

    /// Whether `file` owns its directory as a module: `mod.rs`.
    fn owns_directory(&self, file: &RepoPath) -> Ownership;

    /// `relative` under `base`, with `.` and `..` resolved; nothing when it is absolute or climbs above the repository root.
    fn lexical_join(&self, base: &RepoPath, relative: &Relative) -> Option<RepoPath>;

    /// The path from the root of the file `name` in the directory `height` above `directory`: one `..` for each directory above the
    /// root it lies in.
    fn found_above(&self, directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath;

    /// What `asked` was told of `key`; `pending` when nothing yet, and `key` is wanted.
    fn told<K, V>(&self, asked: &mut Asked<K, V>, key: &K, pending: impl FnOnce() -> V) -> V
    where
        K: Ord + Clone,
        V: Clone;

    /// Whether `asked` wants nothing told.
    fn settlement_of<K, V>(&self, asked: &Asked<K, V>) -> Settlement
    where
        K: Ord;

    /// What is in `directory`, from the paths of the files a request lists and of the manifests it supplies: each name below it once, a
    /// directory when a path goes on below the name.
    fn entries_among(
        &self,
        files: &[ryo_language::FilePath],
        supplied: &[ryo_language::ManifestFile],
        directory: &RepoPath,
    ) -> Vec<Entry>;

    /// Tells `asked` what it wanted: `answer` gives the value of each key the pass met unseen, and the pass is run again.
    fn fulfil<K, V>(&self, asked: &mut Asked<K, V>, answer: impl FnMut(&K) -> V)
    where
        K: Ord;
}

/// Decide which project phases the supplied manifests and requested relations require.
pub(crate) trait SelectProject {
    /// Whether the manifests a run supplies include a manifest of the language.
    fn supply_of(&self, manifests: &[ryo_language::ManifestFile]) -> ManifestSupply;

    /// Whether any of the relations asked for links the source files to one another.
    fn linking_of(&self, wanted: &[ryo_language::Relation]) -> PathLinking;
}
