//! Contract for the `paths` domain concept.
use super::types::{
    Asked, DirectoryEntries, EntryName, Height, JoinedPath, KnownAnswer, Lying, ManifestSupply,
    Ownership, PathLinking, PendingKeys, Relative, RepoPath, Section, SectionPresence, Settlement,
};
use ryo_language::Relation;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// Operations provided by the `paths` domain concept.
pub(crate) trait PathsServicePort {
    /// What a section holds, none when it is absent.
    fn present<T>(&self, section: Section<T>) -> SectionPresence<T>;

    /// The directory a path is in; the root for a path of the root.
    fn directory_of(&self, path: &RepoPath) -> RepoPath;

    /// The last part of a path.
    fn name_of(&self, path: &RepoPath) -> EntryName;

    /// `relative` placed under `directory`, with `.` and `..` resolved; nothing when it climbs out of the repository.
    fn join(&self, directory: &RepoPath, relative: &Relative) -> JoinedPath;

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
    fn lexical_join(&self, base: &RepoPath, relative: &Relative) -> JoinedPath;

    /// The path from the root of the file `name` in the directory `height` above `directory`: one `..` for each directory above the
    /// root it lies in.
    fn found_above(&self, directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath;

    /// Return a known answer or record the key for the next project pass.
    fn told<K, V>(&self, asked: &mut Asked<K, V>, key: &K) -> KnownAnswer<V>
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
        files: &[FilePath],
        supplied: &[ManifestFile],
        directory: &RepoPath,
    ) -> DirectoryEntries;

    /// Drain only the unseen keys requested by the last pass.
    fn pending<K, V>(&self, asked: &mut Asked<K, V>) -> PendingKeys<K>
    where
        K: Ord;
    /// Whether the manifests a run supplies include a manifest of the language.
    fn supply_of(&self, manifests: &[ManifestFile]) -> ManifestSupply;

    /// Whether any of the relations asked for links the source files to one another.
    fn linking_of(&self, wanted: &[Relation]) -> PathLinking;
}
