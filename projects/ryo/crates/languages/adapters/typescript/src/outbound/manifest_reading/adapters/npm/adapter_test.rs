//! The npm adapter runs the manifest reading port's shared cases.
use super::adapter::ManifestReadingNpmAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::packages::types::{PackageName, Version};
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use ryo_language::{FilePath, ManifestFile, ManifestText};
type Input = ();
type Value = ();
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_npm_adapter_holds_the_project_contract"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(()),
}];
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |()| {
        let adapter =
            ManifestReadingNpmAdapter::new(crate::fixtures::contract::QuietKit, Vec::new());
        check(&adapter);
        let read = |text: &str| {
            adapter.declared(&ManifestFile {
                path: FilePath::from("package.json".to_owned()),
                text: ManifestText::from(text.to_owned()),
            })
        };
        assert!(
            read("{}")
                .expect("package without pnpm")
                .overrides
                .is_empty()
        );
        let declared = read(r#"{"overrides":{"a":"1"},"pnpm":{"overrides":{"a":"2","b":"3"}}}"#)
            .expect("combined overrides");
        assert_eq!(
            declared.overrides.get(&PackageName("a".into())),
            Some(&Version("1".into()))
        );
        assert_eq!(
            declared.overrides.get(&PackageName("b".into())),
            Some(&Version("3".into()))
        );
        Ok(())
    });
}
