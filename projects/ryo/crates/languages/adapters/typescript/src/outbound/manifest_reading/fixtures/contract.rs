//! Every project parser accepts an empty package and rejects truncated JSON.
use super::super::interface::ManifestReadingOutboundPort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::interface::PackageLocationsServicePort as _;
use crate::domain::packages::types::{Catalog, CatalogTable, Declared, RepositoryPath};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use std::collections::BTreeMap;

/// The text of the manifest a row hands the adapter.
type Input = &'static str;
/// What the adapter declares for it.
type Value = Declared;
/// A refused manifest: the one way an adapter fails.
type Failure = ();

/// The rows every manifest reading adapter answers alike: an empty package, and truncated JSON.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("empty_package_has_no_edges"),
        word: Word::Succeeds,
        input: || "{}",
        expect: Expect::Value(Declared {
            name: None,
            members: Vec::new(),
            requirements: Vec::new(),
            references: Vec::new(),
            catalogs: CatalogTable {
                default: Catalog(BTreeMap::new()),
                named: BTreeMap::new(),
            },
            base_url: None,
            aliases: Vec::new(),
            extends: Vec::new(),
            overrides: BTreeMap::new(),
        }),
    },
    Case {
        name: CaseName("truncated_json_is_refused"),
        word: Word::Refuses,
        input: || "{",
        expect: Expect::Error(()),
    },
];

/// Checks `adapter` against the port's contract: the shared rows, a claim, and facts about the package beside the manifest read.
pub(crate) fn check(adapter: &impl ManifestReadingOutboundPort) {
    let subject = |text: Input| {
        adapter
            .declared(ManifestRequest {
                manifest: &ManifestFile {
                    path: FilePath::from("package.json".to_owned()),
                    text: ManifestText::from(text.to_owned()),
                },
                candidates: &[],
            })
            .map_err(|error| match error {
                ManifestReadingError::Unreadable(_message) => (),
            })
    };
    cases::run(CASES, Word::Succeeds, subject);
    cases::run(CASES, Word::Refuses, subject);
    // An adapter claims manifest files, and its facts are about a package manifest in the directory of the one it read.
    assert!(
        !adapter.claims().is_empty(),
        "an adapter claims at least one manifest file"
    );
    let manifest = ManifestFile {
        path: FilePath::from("packages/core/package.json".to_owned()),
        text: ManifestText::from("{}".to_owned()),
    };
    let paths = crate::fixtures::contracts::packages();
    assert_eq!(
        paths.directory(RepositoryPath(&adapter.about(&manifest).0)),
        paths.directory(RepositoryPath(manifest.path.as_ref())),
        "the facts of a manifest are about a package manifest in its own directory"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
