//! Contract for the `dependencies` domain concept.

use super::types::{DeclaredDependency, Shared};
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::paths::types::{Asked, RepoPath, Section};
use crate::domain::rust_targets::types::{
    Inheritance, Manifest, Platform, Replacement, Revision, Version,
};
use crate::domain::rust_targets::types::{Library, TargetName};
use ryo_language::{Flag, NameText};

/// Operations provided by the `dependencies` domain concept.
pub(crate) trait Dependencies {
    /// The reader bound to the collaborators chosen for this provider.
    type Reader<
        P: crate::domain::paths::interface::Paths,
        C: crate::domain::conditions::interface::Conditions,
    >: ReadDeclarations;

    /// The batch operation bound to one worker.
    type Batch<
        I: ryo_language::Instruments,
        T: crate::domain::rust_targets::interface::RustTargets,
    >: Batch;

    /// The version requirement as the manifest writes it, empty when it writes none.
    fn requirement_text<'a>(&self, requirement: &'a Section<Version>) -> NameText<'a>;

    /// A revision of a git repository as the manifest writes it, empty when it writes none.
    fn revision_text<'a>(&self, revision: &'a Section<Revision>) -> NameText<'a>;

    /// How the manifest spells taking the requirement from the workspace, empty when it writes its own.
    fn catalog_text(&self, inheritance: Inheritance) -> NameText<'static>;

    /// Where `[patch]` or `[replace]` takes a package from, as written: its directory or the URL of its git repository; empty when
    /// none does.
    fn replacement_text<'a>(&self, replacement: &'a Section<Replacement>) -> NameText<'a>;

    /// Whether a Cargo version requirement admits one version only: one of the comparators it joins with commas is `=` with a major, a
    /// minor and a patch (`=1.2.3`, `=1.2.3-rc.1`). A bare `1.2.3` is Cargo's caret, a range; `=1.2` admits every `1.2.x`.
    fn exactness(&self, requirement: &Section<Version>) -> Flag;
}

/// Perform the file-wide dependencies operation.
pub(crate) trait Batch {
    /// Crate names for Cargo aliases.
    type Targets;
    /// The provider's measurement kit.
    type Instruments;
    /// Select naming and measurement once for a link pass.
    fn new(targets: Self::Targets, instruments: Self::Instruments) -> Self;
    /// Emit the bindings of local, non-self library dependencies, including their insertion into the caller's index.
    fn visit_externs(
        &self,
        dependencies: &[super::types::Dependency],
        libraries: &std::collections::BTreeMap<RepoPath, Library>,
        emit: impl FnMut(&super::types::Dependency, &RepoPath, &Library, TargetName),
    );
}

/// Resolve manifest declarations against repository paths and platform conditions.
pub(crate) trait ReadDeclarations {
    /// Resolves repository-relative files and directories.
    type Paths;
    /// Interprets platform conditions in Cargo manifests.
    type Conditions;
    /// Bind declaration discovery at registration.
    fn new(paths: Self::Paths, conditions: Self::Conditions) -> Self;
    /// The dependencies of the manifest in `directory`, each with the manifest of its package when it names a directory of the repository.
    fn declared_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        shared: Shared<'_>,
        platforms: &mut Asked<Platform, PlatformCondition>,
    ) -> Vec<DeclaredDependency>;
}
