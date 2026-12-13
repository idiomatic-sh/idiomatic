//! The pnpm adapter runs the manifest reading port's shared cases.
use super::adapter::ManifestReadingPnpmAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use ryo_language::{FilePath, ManifestFile, ManifestText};
type Input = ();
type Value = ();
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_pnpm_adapter_holds_the_project_contract"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(()),
}];
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |()| {
        let adapter = ManifestReadingPnpmAdapter::new(
            crate::fixtures::contract::QuietKit,
            crate::domain::packages::service::PackagesService,
            crate::domain::catalogs::service::CatalogsService,
        );
        check(&adapter);
        let read = |text: &str| {
            adapter.declared(crate::outbound::manifest_reading::types::ManifestRequest {
                manifest: &ManifestFile {
                    path: FilePath::from("pnpm-workspace.yaml".to_owned()),
                    text: ManifestText::from(text.to_owned()),
                },
                candidates: &[],
            })
        };
        for empty in ["", "null", "# a comment"] {
            assert_eq!(
                read(empty).expect("empty workspace"),
                crate::domain::packages::types::Declared::default()
            );
        }
        let _refusal = read("packages: [").expect_err("malformed YAML");
        Ok(())
    });
}
