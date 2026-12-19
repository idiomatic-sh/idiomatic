//! A group of the contract's cases.
//!
//! The case `metadata_rejection_and_dependency_refusal_have_independent_applicability`.
use super::ReaderOutcome;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestInput;
use ryo_language::connection::concepts::manifest::types::ManifestSink;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as _;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

fn metadata_rejection_and_dependency_refusal_have_independent_applicability() -> String {
    let mut seen: Vec<String> = Vec::new();
    let contract = super::pep_contract();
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
        Ok(both) => record_both(&mut seen, &request, &both),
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

/// Records package-dependency and manifest-diagnostic reader outcomes for the combined resolution.
fn record_both(seen: &mut Vec<String>, request: &ProjectRequest<'_>, both: &Resolved<Linked>) {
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
        request,
        derived: &both.derived,
    };
    let mut dependencies = ReaderOutcome::default();
    let ManifestReader::Declared {
        read: read_dependencies,
        ..
    } = PackageDependencyItem::READER;
    read_dependencies(
        &crate::fixtures::manifest::worker(),
        &input,
        &mut symbols,
        ManifestSink::from(&mut dependencies),
    );
    seen.push(format!("{:?}", dependencies.rows));
    seen.push(format!("{:?}", !dependencies.partial.is_empty()));
    let mut diagnostics = ReaderOutcome::default();
    let ManifestReader::Declared {
        read: read_diagnostics,
        ..
    } = ManifestDiagnosticItem::READER;
    read_diagnostics(
        &crate::fixtures::manifest::worker(),
        &input,
        &mut symbols,
        ManifestSink::from(&mut diagnostics),
    );
    seen.push(format!("{:?}", diagnostics.rows));
    seen.push(format!("{:?}", diagnostics.partial.is_empty()));
}

type Input = ();
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("metadata_rejection_and_dependency_refusal_have_independent_applicability"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("true|true|true|1|1|true|1|0|true|1|true|true"),
}];

fn subject((): Input) -> Value {
    let observed = metadata_rejection_and_dependency_refusal_have_independent_applicability();
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
