//! A group of the contract's cases.
//!
//! The case `metadata_rejection_and_dependency_refusal_have_independent_applicability`.
use super::support;
use super::support::ReaderOutcome;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use crate::fixtures::contract::QuietKit;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    FilePath, GivenProjectInventory, ManifestFile, ManifestInput, ManifestItem as _, ManifestSink,
    ManifestText, ObservedEntries, ProjectRequest, ProjectSearchScope, Relation, Repository,
    RootPath, Symbols,
};

pub(crate) fn metadata_rejection_and_dependency_refusal_have_independent_applicability() -> String {
    let mut seen: Vec<String> = Vec::new();
    let contract = support::pep_contract();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let files = [FilePath::from("pyproject.toml".to_owned())];
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from(
            "[project]\nname = 'example'\nversion = '1.0'\ndependencies = [1]\n".to_owned(),
        ),
    }];
    let wanted_meta = [Relation::ManifestDiagnostic, Relation::SyntaxError];
    let wanted_both = [
        Relation::ManifestDiagnostic,
        Relation::SyntaxError,
        Relation::PackageDependency,
    ];
    let wanted_unrelated = [Relation::SyntaxError];
    let mut request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Given,
        root: &root,
        files: &files,
        manifests: &manifests,
        notes: &[],
        wanted: &wanted_meta,
    };
    match contract.resolve(&request) {
        Ok(metadata) => {
            seen.push(format!("{:?}", metadata.refused.is_empty()));
            seen.push(format!(
                "{:?}",
                metadata.derived.packages.packages.is_empty()
            ));
            seen.push(format!(
                "{:?}",
                metadata.derived.packages.refused.is_empty()
            ));
            seen.push(format!(
                "{:?}",
                metadata.derived.manifest_validation.files[0]
                    .validation
                    .diagnostics
                    .len()
            ));
        }
        Err(error) => seen.push(format!("{error:?}")),
    }
    request.wanted = &wanted_both;
    match contract.resolve(&request) {
        Ok(both) => {
            seen.push(format!("{:?}", both.refused.len()));
            seen.push(format!("{:?}", both.derived.packages.packages.is_empty()));
            seen.push(format!(
                "{:?}",
                both.derived.manifest_validation.files[0]
                    .validation
                    .diagnostics
                    .len()
            ));
            let mut symbols = Symbols::default();
            let input = ManifestInput {
                request: &request,
                derived: &both.derived,
            };
            let mut dependencies = ReaderOutcome::default();
            (PackageDependencyItem::READER.read)(
                &QuietKit,
                &input,
                &mut symbols,
                ManifestSink::from(&mut dependencies),
            );
            seen.push(format!("{:?}", dependencies.rows));
            seen.push(format!("{:?}", !dependencies.partial.is_empty()));
            let mut diagnostics = ReaderOutcome::default();
            (ManifestDiagnosticItem::READER.read)(
                &QuietKit,
                &input,
                &mut symbols,
                ManifestSink::from(&mut diagnostics),
            );
            seen.push(format!("{:?}", diagnostics.rows));
            seen.push(format!("{:?}", diagnostics.partial.is_empty()));
        }
        Err(error) => seen.push(format!("{error:?}")),
    }
    request.wanted = &wanted_unrelated;
    match contract.resolve(&request) {
        Ok(unrelated) => {
            seen.push(format!("{:?}", unrelated.refused.is_empty()));
        }
        Err(error) => seen.push(format!("{error:?}")),
    }
    seen.join("|")
}
