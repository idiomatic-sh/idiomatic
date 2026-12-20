//! Deterministic project assembly and manifest classification.
use super::types::{
    Directory, GoModules, ManifestList, ManifestPath, ManifestRefusals, Manifestness,
};
use ryo_language::author::types::FilePath;
/// Resolve accepted and refused entries in repository order.
pub(crate) trait ModulesServicePort: Send + Sync {
    /// Identify the manifest parser for a path.
    fn manifestness_of(&self, path: &FilePath) -> Manifestness;
    /// Identify the directory holding a manifest.
    fn directory_of<'a>(&self, manifest: &'a ManifestPath) -> Directory<'a>;
    /// Sort each set stably by repository-relative path.
    fn assemble(&self, manifests: ManifestList, refused: ManifestRefusals) -> GoModules;
}
