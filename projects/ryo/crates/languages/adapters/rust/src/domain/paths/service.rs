//! The `paths` service: free functions named by verb that place and cut the paths of a repository, with no IO and no ports.
use super::constants::{CUTS, DIRECTORY_OWNER, HERE, MANIFEST, SEPARATOR, UP};
use super::interface::PathsServicePort;
use super::types::{
    Asked, DirectoryEntries, JoinedPath, KnownAnswer, Lying, ManifestSupply, Ownership,
    PathLinking, PendingKeys, Relative, SectionPresence, Settlement,
};
use crate::domain::paths::types::{Entry, EntryKind, EntryName, Height, RepoPath, Section};
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// What a section holds, none when it is absent.
fn present<T>(section: Section<T>) -> Option<T> {
    match section {
        Section::Present(value) => Some(value),
        Section::Absent => None,
    }
}

/// The directory a path is in; the root for a path of the root.
#[must_use = "discarding the returned value drops computed data"]
fn directory_of(path: &RepoPath) -> RepoPath {
    RepoPath(
        path.rsplit_once(SEPARATOR)
            .map(|(directory, _)| directory)
            .unwrap_or_default()
            .into(),
    )
}

/// The last part of a path.
#[must_use = "discarding the returned value drops computed data"]
fn name_of(path: &RepoPath) -> EntryName {
    EntryName(path.rsplit(SEPARATOR).next().unwrap_or_default().into())
}

/// `relative` placed under `directory`, with `.` and `..` resolved; nothing when it is absolute or climbs out of the repository.
#[must_use = "discarding the returned value drops computed data"]
fn join(directory: &RepoPath, relative: &Relative) -> Option<RepoPath> {
    let bytes = relative.0.as_bytes();
    let absolute = relative.0.starts_with(CUTS)
        || (bytes.len() >= 2
            && bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes.get(1) == Some(&b':'));
    if absolute {
        return None;
    }
    let mut parts: Vec<&str> = directory
        .split(SEPARATOR)
        .filter(|part| !part.is_empty())
        .collect();
    for part in relative.0.split(CUTS) {
        if part.is_empty() || part == HERE {
            continue;
        }
        if part == UP {
            parts.truncate(parts.len().checked_sub(1)?);
        } else {
            parts.push(part);
        }
    }
    Some(RepoPath(parts.join(SEPARATOR).into()))
}

/// `relative` placed under `directory` as it is written: Cargo keeps a declared path of a target as it was declared, `..` and all.
#[must_use = "discarding the returned value drops computed data"]
fn written(directory: &RepoPath, relative: &Relative) -> RepoPath {
    let relative: &str = &relative.0;
    let relative = relative
        .strip_prefix(HERE)
        .and_then(|rest| rest.strip_prefix(SEPARATOR))
        .unwrap_or(relative);
    if directory.is_empty() {
        RepoPath(relative.into())
    } else {
        RepoPath([&**directory, SEPARATOR, relative].concat().into())
    }
}

/// The manifest in a directory.
#[must_use = "discarding the returned value drops computed data"]
fn manifest_in(directory: &RepoPath) -> RepoPath {
    written(directory, &Relative(MANIFEST.into()))
}

/// Whether `path` is `directory` or lies below it.
#[must_use = "discarding the returned value drops computed data"]
fn within(path: &RepoPath, directory: &RepoPath) -> Lying {
    if directory.is_empty()
        || path == directory
        || path
            .strip_prefix(&**directory)
            .is_some_and(|rest| rest.starts_with(SEPARATOR))
    {
        Lying::Within
    } else {
        Lying::Apart
    }
}

/// `file`'s name without its extension.
#[must_use = "discarding the returned value drops computed data"]
fn stem(file: &RepoPath) -> EntryName {
    let name = file.rsplit(SEPARATOR).next().unwrap_or(&**file);
    EntryName(name.rsplit_once('.').map_or(name, |(stem, _)| stem).into())
}

/// Whether `file` owns its directory as a module: `mod.rs`.
#[must_use = "discarding the returned value drops computed data"]
fn owns_directory(file: &RepoPath) -> Ownership {
    if file.rsplit(SEPARATOR).next() == Some(DIRECTORY_OWNER) {
        Ownership::Owns
    } else {
        Ownership::Shares
    }
}

/// `relative` under `base`, with `.` and `..` resolved; nothing when it is absolute or climbs above the repository root.
#[must_use = "discarding the returned value drops computed data"]
fn lexical_join(base: &RepoPath, relative: &Relative) -> Option<RepoPath> {
    join(base, relative)
}

/// The path from the root of the file `name` in the directory `height` above `directory`: one `..` for each directory above the
/// root it lies in.
#[must_use = "discarding the returned value drops computed data"]
fn found_above(directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath {
    let mut parts: Vec<&str> = directory
        .split(SEPARATOR)
        .filter(|part| !part.is_empty())
        .collect();
    let climbed = usize::try_from(height.0).unwrap_or(usize::MAX);
    match parts.len().checked_sub(climbed) {
        Some(kept) => parts.truncate(kept),
        None => parts = vec![UP; climbed.saturating_sub(parts.len())],
    }
    parts.push(&name.0);
    RepoPath(parts.join(SEPARATOR).into())
}

/// Return a known answer or record the key for the next project pass.
fn told<K, V>(asked: &mut Asked<K, V>, key: &K) -> Option<V>
where
    K: Ord + Clone,
    V: Clone,
{
    if let Some(seen) = asked.seen.get(key) {
        return Some(seen.clone());
    }
    asked.wanted.extend([key.clone()]);
    None
}

/// Whether `asked` wants nothing told.
#[must_use = "discarding the returned value drops computed data"]
fn settlement_of<K, V>(asked: &Asked<K, V>) -> Settlement
where
    K: Ord,
{
    if asked.wanted.is_empty() {
        Settlement::Settled
    } else {
        Settlement::Wanting
    }
}

/// What is in `directory`, from the paths of the files a request lists and of the manifests it supplies: each name below it once, a
/// directory when a path goes on below the name.
#[must_use = "discarding the returned value drops computed data"]
fn entries_among(
    files: &[FilePath],
    supplied: &[ManifestFile],
    directory: &RepoPath,
) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    let paths = files
        .iter()
        .map(AsRef::<str>::as_ref)
        .chain(supplied.iter().map(|manifest| manifest.path.as_ref()));
    for path in paths {
        let rest = if directory.0.is_empty() {
            Some(path)
        } else {
            path.strip_prefix(&*directory.0)
                .and_then(|rest| rest.strip_prefix(SEPARATOR))
        };
        let Some(rest) = rest else {
            continue;
        };
        let (name, kind) = match rest.split_once(SEPARATOR) {
            Some((name, _)) => (name, EntryKind::Directory),
            None => (rest, EntryKind::File),
        };
        if !name.is_empty() && !found.iter().any(|each| &*each.name == name) {
            found.push(Entry {
                name: EntryName(name.into()),
                kind,
            });
        }
    }
    found
}

/// Whether the manifests a run supplies include a manifest of the language.
#[must_use = "discarding the returned value drops computed data"]
fn supply_of(manifests: &[ManifestFile]) -> ManifestSupply {
    if manifests
        .iter()
        .any(|manifest| *name_of(&RepoPath(manifest.path.as_ref().into())).0 == *MANIFEST)
    {
        ManifestSupply::Manifest
    } else {
        ManifestSupply::NoManifest
    }
}

/// Whether any of the relations asked for links the source files to one another.
#[must_use = "discarding the returned value drops computed data"]
fn linking_of(wanted: &[Relation]) -> PathLinking {
    if wanted
        .iter()
        .any(|each| matches!(each, Relation::SourceDependency | Relation::AnalyzedSource))
    {
        PathLinking::Asked
    } else {
        PathLinking::NotAsked
    }
}

/// Measured service implementing `Paths`.
#[derive(Clone, Debug)]
pub(super) struct PathsService<I> {
    /// Recorder selected for this project worker.
    instruments: I,
}

impl<I: Instruments> PathsService<I> {
    /// Bind the project worker to the selected policies and recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<Kit: Instruments> PathsServicePort for PathsService<Kit> {
    fn present<T>(&self, section: Section<T>) -> SectionPresence<T> {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.present)
            )),
            || SectionPresence::from(present(section)),
        )
    }

    fn directory_of(&self, path: &RepoPath) -> RepoPath {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.directory_of)
            )),
            || directory_of(path),
        )
    }

    fn name_of(&self, path: &RepoPath) -> EntryName {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.name_of)
            )),
            || name_of(path),
        )
    }

    fn join(&self, directory: &RepoPath, relative: &Relative) -> JoinedPath {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.join)
            )),
            || JoinedPath::from(join(directory, relative)),
        )
    }

    fn written(&self, directory: &RepoPath, relative: &Relative) -> RepoPath {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.written)
            )),
            || written(directory, relative),
        )
    }

    fn manifest_in(&self, directory: &RepoPath) -> RepoPath {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.manifest_in)
            )),
            || manifest_in(directory),
        )
    }

    fn within(&self, path: &RepoPath, directory: &RepoPath) -> Lying {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.within)
            )),
            || within(path, directory),
        )
    }

    fn stem(&self, file: &RepoPath) -> EntryName {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.stem)
            )),
            || stem(file),
        )
    }

    fn owns_directory(&self, file: &RepoPath) -> Ownership {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.owns_directory)
            )),
            || owns_directory(file),
        )
    }

    fn lexical_join(&self, base: &RepoPath, relative: &Relative) -> JoinedPath {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.lexical_join)
            )),
            || JoinedPath::from(lexical_join(base, relative)),
        )
    }

    fn found_above(&self, directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.found_above)
            )),
            || found_above(directory, height, name),
        )
    }

    fn told<K, V>(&self, asked: &mut Asked<K, V>, key: &K) -> KnownAnswer<V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.told)
            )),
            || KnownAnswer::from(told(asked, key)),
        )
    }

    fn settlement_of<K, V>(&self, asked: &Asked<K, V>) -> Settlement
    where
        K: Ord,
    {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.settlement_of)
            )),
            || settlement_of(asked),
        )
    }

    fn entries_among(
        &self,
        files: &[FilePath],
        supplied: &[ManifestFile],
        directory: &RepoPath,
    ) -> DirectoryEntries {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.entries_among)
            )),
            || DirectoryEntries(entries_among(files, supplied, directory)),
        )
    }

    fn pending<K, V>(&self, asked: &mut Asked<K, V>) -> PendingKeys<K>
    where
        K: Ord,
    {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathsService.pending)
            )),
            || PendingKeys(std::mem::take(&mut asked.wanted)),
        )
    }

    fn supply_of(&self, manifests: &[ManifestFile]) -> ManifestSupply {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PathsService.supply_of)
        )));
        let answer = supply_of(manifests);
        self.instruments.leave(start, &[]);
        answer
    }

    fn linking_of(&self, wanted: &[Relation]) -> PathLinking {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PathsService.linking_of)
        )));
        let answer = linking_of(wanted);
        self.instruments.leave(start, &[]);
        answer
    }
}
