//! The bun adapter runs the manifest reading port's shared cases.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{PackageName, Version};
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::fixtures::fake::SelectedCatalog;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;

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
    cases::run(CASES, Word::Succeeds, |()| {
        crate::outbound::manifest_reading::fixtures::contract::check(&super::factory::new(
            QuietKit,
            crate::fixtures::contracts::catalogs(),
        ));
        selected_policies();
        Ok(())
    });
}

/// Exercise the reader with alternative policies using the real parser.
fn selected_policies() {
    let adapter = super::factory::new(QuietKit, SelectedCatalog);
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
