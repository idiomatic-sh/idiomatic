//! The bun adapter runs the manifest reading port's shared cases.
use super::adapter::ManifestReadingBunAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::packages::types::{PackageName, Version};
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::fixtures::fake::SelectedCatalog;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{FilePath, ManifestFile, ManifestText};
type Input = ();
type Value = ();
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_bun_adapter_holds_the_project_contract"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(()),
}];
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |()| {
        check(&ManifestReadingBunAdapter::new(
            crate::fixtures::contract::QuietKit,
            crate::domain::catalogs::service::CatalogsService,
        ));
        selected_policies();
        Ok(())
    });
}

/// Exercise the reader with alternative policies using the real parser.
fn selected_policies() {
    let adapter =
        ManifestReadingBunAdapter::new(crate::fixtures::contract::QuietKit, SelectedCatalog);
    let declared = adapter
        .declared(ManifestRequest {
            manifest: &ManifestFile {
                path: FilePath::from("package.json".to_owned()),
                text: ManifestText::from(r#"{"catalog":{"lib":"1"}}"#.to_owned()),
            },
            candidates: &[],
        })
        .expect("valid manifest");
    assert_eq!(
        declared
            .catalogs
            .default
            .0
            .get(&PackageName("selected".into())),
        Some(&Version("1".into()))
    );
}
