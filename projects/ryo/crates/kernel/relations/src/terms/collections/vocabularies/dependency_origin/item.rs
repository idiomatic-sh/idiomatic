//! The dependency origin vocabulary.
use super::super::interface::{Term, WordBlock};
use ryo_table::NameText;
use ryo_tree::ChildOrdinal;

/// Where a dependency says the package it needs comes from, as its manifest writes it: how the package is found, not whether the
/// repository holds it (the row's `target` says that). A requirement that names a package by a version range is `registry` even when a
/// workspace member of that name answers it.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    strum::IntoStaticStr,
    strum::EnumCount,
    strum::EnumIter,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u8)]
pub enum DependencyOrigin {
    /// A package index, by the package's name and a version.
    Registry,
    /// A directory, by its path.
    Path,
    /// A git repository, by its URL.
    Git,
    /// An archive, by its URL.
    Url,
    /// A member of the manifest's own workspace, by its name.
    Workspace,
}

vocabulary_ordinals! {
    DependencyOrigin, Origin;
    Registry = 0,
    Path = 1,
    Git = 2,
    Url = 3,
    Workspace = 4,
}
