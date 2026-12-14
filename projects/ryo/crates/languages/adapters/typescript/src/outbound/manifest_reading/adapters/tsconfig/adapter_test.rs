//! The tsconfig adapter runs the manifest reading port's shared cases.
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::packages::types::ManifestPath;
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::fixtures::fake::Relocated;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{FilePath, ManifestFile, ManifestText};
type Input = ();
type Value = ();
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_tsconfig_adapter_holds_the_project_contract"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(()),
}];
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |()| {
        check(&super::factory::new(
            crate::fixtures::contract::QuietKit,
            crate::fixtures::contracts::packages(),
        ));
        selected_policies();
        Ok(())
    });
}

/// Exercise the reader with alternative policies using the real parser.
fn selected_policies() {
    let adapter = super::factory::new(
        crate::fixtures::contract::QuietKit,
        Relocated(crate::fixtures::contracts::packages()),
    );
    let declared = adapter
        .declared(ManifestRequest {
            manifest: &ManifestFile {
                path: FilePath::from("tsconfig.json".to_owned()),
                text: ManifestText::from(r#"{"compilerOptions":{"baseUrl":"src"}}"#.to_owned()),
            },
            candidates: &[],
        })
        .expect("valid manifest");
    assert_eq!(declared.base_url, Some(ManifestPath("selected/src".into())));
}
