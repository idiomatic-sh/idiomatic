//! The types of the `paths` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use std::collections::btree_set::IntoIter as BTreeSetIntoIter;
use std::collections::btree_set::Iter as BTreeSetIter;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::ops::{Deref, DerefMut};
use std::vec::IntoIter as VecIntoIter;

/// Whether a path is a directory or lies below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lying {
    /// It is the directory, or below it.
    Within,
    /// It is elsewhere.
    Apart,
}

/// Whether a file owns the directory it is in as a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// It does: it is `mod.rs`.
    Owns,
    /// It does not.
    Shares,
}

/// A path written relative to a directory: a name, a few names joined with `/`, or a path that climbs with `..`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Relative(pub Box<str>);

impl Deref for Relative {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// A part of a manifest, or of what a file system holds, that may be absent.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Section<T> {
    /// The manifest has none.
    #[default]
    Absent,
    /// The manifest has it.
    Present(T),
}

/// One thing in a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its name.
    pub name: EntryName,
    /// Whether it is a directory.
    pub kind: EntryKind,
}

/// A place where a file might be, and what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    /// Where: how far above the directory looked from.
    pub height: Height,
    /// The text of the file; none when it is not there.
    pub text: Section<FileText>,
}

/// How many directories above a directory one is: none for the directory itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Height(pub u32);

/// Where a path lands: in the repository, at a path from its root, or outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// In the repository.
    Inside(RepoPath),
    /// Outside it.
    Outside,
}

/// The text of a file the machine holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FileText(pub Box<str>);

impl Deref for FileText {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for FileText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// The name of one thing in a directory.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct EntryName(pub Box<str>);

impl Deref for EntryName {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for EntryName {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// A place in a repository, written from its root with `/`; the root itself is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RepoPath(pub Box<str>);

impl Deref for RepoPath {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for RepoPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Whether a thing in a directory is a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    /// A directory.
    Directory,
    /// Anything else.
    File,
}

/// Whether a path matches a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Matching {
    /// It does.
    Matches,
    /// It does not.
    Differs,
}

/// What a pass has been told of the things it asks about, and what it still wants told: the domain never reads, so a pass that meets
/// something unseen records it as wanted and goes on with a stand-in; whoever drives the pass reads what is wanted and runs it again.
#[derive(Clone, Debug)]
pub(crate) struct Asked<K: Ord, V> {
    /// What has been told, by what it is about.
    pub seen: BTreeMap<K, V>,
    /// What the pass met unseen since it began.
    pub wanted: BTreeSet<K>,
}

impl<K: Ord, V> Default for Asked<K, V> {
    fn default() -> Self {
        Self {
            seen: BTreeMap::new(),
            wanted: BTreeSet::new(),
        }
    }
}

/// Whether a pass met something unseen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settlement {
    /// It did not: the pass answered from what it was told.
    Settled,
    /// It did: what it answered stands on stand-ins, and what it wants is to be read.
    Wanting,
}

/// Whether the manifests a run supplies include a manifest of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ManifestSupply {
    /// One is supplied.
    Manifest,
    /// None is.
    NoManifest,
}

/// Whether a run asks for relations that link the source files to one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathLinking {
    /// It does.
    Asked,
    /// It does not.
    NotAsked,
}

/// Ordered set of repository paths.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RepoPathSet(pub(crate) BTreeSet<RepoPath>);

impl Deref for RepoPathSet {
    type Target = BTreeSet<RepoPath>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for RepoPathSet {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for RepoPathSet {
    type Item = RepoPath;
    type IntoIter = BTreeSetIntoIter<RepoPath>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RepoPathSet {
    type Item = &'a RepoPath;
    type IntoIter = BTreeSetIter<'a, RepoPath>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl From<BTreeSet<RepoPath>> for RepoPathSet {
    fn from(value: BTreeSet<RepoPath>) -> Self {
        Self(value)
    }
}

impl FromIterator<RepoPath> for RepoPathSet {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = RepoPath>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Ordered sequence of repository paths.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RepoPathList(pub(crate) Vec<RepoPath>);

impl Deref for RepoPathList {
    type Target = Vec<RepoPath>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for RepoPathList {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for RepoPathList {
    type Item = RepoPath;
    type IntoIter = VecIntoIter<RepoPath>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<RepoPath>> for RepoPathList {
    fn from(value: Vec<RepoPath>) -> Self {
        Self(value)
    }
}

/// Direct entries listed under one repository directory.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DirectoryEntries(pub(crate) Vec<Entry>);

impl Deref for DirectoryEntries {
    type Target = Vec<Entry>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for DirectoryEntries {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for DirectoryEntries {
    type Item = Entry;
    type IntoIter = VecIntoIter<Entry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<Entry>> for DirectoryEntries {
    fn from(value: Vec<Entry>) -> Self {
        Self(value)
    }
}

/// Unseen keys drained from an `Asked` lookup table.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingKeys<K: Ord>(pub(crate) BTreeSet<K>);

impl<K: Ord> Default for PendingKeys<K> {
    fn default() -> Self {
        Self(BTreeSet::new())
    }
}

impl<K: Ord> Deref for PendingKeys<K> {
    type Target = BTreeSet<K>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K: Ord> DerefMut for PendingKeys<K> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<K: Ord> IntoIterator for PendingKeys<K> {
    type Item = K;
    type IntoIter = BTreeSetIntoIter<K>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<K: Ord> From<BTreeSet<K>> for PendingKeys<K> {
    fn from(value: BTreeSet<K>) -> Self {
        Self(value)
    }
}

/// Result of extracting an optional manifest section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SectionPresence<T> {
    /// The section is present with this value.
    Present(T),
    /// The section is absent.
    Absent,
}

impl<T> From<Option<T>> for SectionPresence<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(inner) => Self::Present(inner),
            None => Self::Absent,
        }
    }
}

impl<T> From<SectionPresence<T>> for Option<T> {
    fn from(value: SectionPresence<T>) -> Self {
        match value {
            SectionPresence::Present(inner) => Some(inner),
            SectionPresence::Absent => None,
        }
    }
}

/// Result of joining a relative path under a repository directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JoinedPath {
    /// Resolved to this path within the repository.
    Within(RepoPath),
    /// Absolute or climbs above the repository root.
    Outside,
}

impl From<Option<RepoPath>> for JoinedPath {
    fn from(value: Option<RepoPath>) -> Self {
        match value {
            Some(path) => Self::Within(path),
            None => Self::Outside,
        }
    }
}

impl From<JoinedPath> for Option<RepoPath> {
    fn from(value: JoinedPath) -> Self {
        match value {
            JoinedPath::Within(path) => Some(path),
            JoinedPath::Outside => None,
        }
    }
}

/// Result of consulting an `Asked` cache for one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KnownAnswer<V> {
    /// Previously supplied answer for this key.
    Known(V),
    /// Not yet supplied; recorded as wanted for the next pass.
    Unknown,
}

impl<V> From<Option<V>> for KnownAnswer<V> {
    fn from(value: Option<V>) -> Self {
        match value {
            Some(inner) => Self::Known(inner),
            None => Self::Unknown,
        }
    }
}

impl<V> From<KnownAnswer<V>> for Option<V> {
    fn from(value: KnownAnswer<V>) -> Self {
        match value {
            KnownAnswer::Known(inner) => Some(inner),
            KnownAnswer::Unknown => None,
        }
    }
}
