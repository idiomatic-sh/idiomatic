//! A group of the contract's cases.
//!
//! The case `primary_metadata_rejection_keeps_real_dependency_projection`.

use super::support::pep_contract;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    FileId, FilePath, GivenProjectInventory, ManifestFile, ManifestText, ObservedEntries,
    ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath,
};

pub(crate) fn primary_metadata_rejection_keeps_real_dependency_projection() -> String {
    let mut seen: Vec<String> = Vec::new();
    let contract = pep_contract();
    let text = "[project]\nname = 'example'\nversion = '1.0'\nauthors = [{email = 1}]\ndependencies = ['requests>=2']\n";
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let files = [FilePath::from("pyproject.toml".to_owned())];
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from(text.to_owned()),
    }];
    let wanted = [Relation::ManifestDiagnostic, Relation::PackageDependency];
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Given,
        root: &root,
        files: &files,
        manifests: &manifests,
        notes: &[],
        wanted: &wanted,
    };
    match contract.resolve(&request) {
        Ok(resolved) => {
            seen.push(format!("{:?}", resolved.refused.is_empty()));
            seen.push(format!("{:?}", resolved.derived.packages.packages.len()));
            seen.push(format!(
                "{:?}",
                resolved.derived.packages.packages[0].declared.requirements[0]
                    .written
                    .0
                    .as_ref()
            ));
            seen.push(format!(
                "{:?}",
                resolved.derived.manifest_validation.files[0].file == FileId::from(0_u32)
            ));
            seen.push(format!(
                "{:?}",
                resolved.derived.manifest_validation.files[0]
                    .validation
                    .diagnostics
                    .len()
            ));
            seen.push(format!(
                "{:?}",
                resolved.derived.manifest_validation.incomplete.is_empty()
            ));
        }
        Err(error) => seen.push(format!("{error:?}")),
    }
    seen.join("|")
}
