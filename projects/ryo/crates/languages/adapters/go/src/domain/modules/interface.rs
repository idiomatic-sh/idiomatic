//! Contract for the `modules` domain concept.

use super::types::{
    Diagnosed, Directory, FilePlacement, GoModules, Located, Manifest, ManifestPath,
    ManifestRefusal, Manifestness, ModuleMapping, Relative, Replacement, Replacing, RequiredLine,
    Wired, Wiring, WorkspaceMembership,
};
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::types::Unquoted;
use ryo_language::{FileId, FilePath, Position};

/// Operations over Go module/workspace manifests and `go.mod` trees.
pub(crate) trait Modules {
    /// Classifies a path as `go.mod`, `go.work`, or other.
    fn manifestness_of(&self, path: &FilePath) -> Manifestness;
    /// Returns the containing directory of a manifest path.
    fn directory_of<'a>(&self, manifest: &'a ManifestPath) -> Directory<'a>;
    /// Resolves a relative path from `from` within the repository root.
    fn resolve(&self, from: Directory<'_>, relative: Relative<'_>) -> Option<Located>;
    /// Finds the `FileId` of `manifest` among `files`.
    fn file_of(&self, files: &[FilePath], manifest: &ManifestPath) -> Option<FileId>;
    /// Project-wide assembler bound at provider construction.
    type Assembler<I: ryo_language::Instruments>: AssembleModules;
    /// Bind a kit to module assembly.
    fn assembler<I>(&self, instruments: I) -> Self::Assembler<I>
    where
        I: ryo_language::Instruments;
    /// Collects diagnostics for refused manifests present in `files`.
    fn diagnoses_in(&self, files: &[FilePath], modules: &GoModules) -> Vec<Diagnosed>;
    /// Resolves package dependency wirings across modules.
    fn wirings_in(&self, files: &[FilePath], modules: &GoModules) -> Wired<Wiring>;
    /// Formats a `replace` target for `package_dependency`.
    fn replacement_text(&self, replacement: Option<&Replacement>) -> Replacing;
    /// Resolves workspace members declared by `go.work` files.
    fn holdings_in(&self, files: &[FilePath], modules: &GoModules) -> Wired<WorkspaceMembership>;
    /// Assigns each file in `files` to its nearest enclosing Go module.
    fn placed_in(&self, files: &[FilePath], modules: &GoModules) -> Wired<FilePlacement>;
    /// Decodes a `go.mod` word token (unquoting if quoted).
    fn word_text<'a>(
        &self,
        tree: &WalkedTree<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> Unquoted<'a>;
    /// Returns the requirement written on a `go.mod` `ModLine`, if any.
    fn required_at(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<RequiredLine>;
    /// Returns the `Mapping` row info for a `go.mod` file or `require` block.
    fn mapping_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ModuleMapping>;
}

/// Assemble the accepted and refused manifests in deterministic repository order.
pub(crate) trait AssembleModules {
    /// Sort both lists by path, retaining the source order of duplicate paths.
    fn assemble(&self, manifests: Vec<Manifest>, refused: Vec<ManifestRefusal>) -> GoModules;
}
