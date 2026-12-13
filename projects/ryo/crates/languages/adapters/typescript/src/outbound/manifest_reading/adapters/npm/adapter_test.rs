//! The npm adapter runs the manifest reading port's shared cases.
use super::adapter::ManifestReadingNpmAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::catalogs::interface::ReadRequirements;
use crate::domain::packages::types::{
    Binding, Directory, ManifestPath, PackageName, Requirement, Spec, Version,
};
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{DependencyKind, FilePath, ManifestFile, ManifestText, Optionality};

/// Make substitutions observable in the declarations produced by the reader.
struct PinnedRequirements<R>(R);
impl<R: ReadRequirements> ReadRequirements for PinnedRequirements<R> {
    fn requirement(
        &self,
        base: Directory<'_>,
        binding: Binding<'_>,
        _spec: Spec<'_>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> Requirement {
        self.0
            .requirement(base, binding, Spec("1.2.3"), kind, optional)
    }
}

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
        let adapter = ManifestReadingNpmAdapter::new(
            crate::fixtures::contract::QuietKit,
            crate::domain::packages::service::PackagesService,
            crate::domain::catalogs::service::CatalogsService,
            crate::catalog_resolver(crate::fixtures::contract::QuietKit),
        );
        check(&adapter);
        let read = |text: &str| {
            adapter.declared(ManifestRequest {
                manifest: &ManifestFile {
                    path: FilePath::from("package.json".to_owned()),
                    text: ManifestText::from(text.to_owned()),
                },
                candidates: &[],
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
        let linked = ManifestReadingNpmAdapter::new(
            crate::fixtures::contract::QuietKit,
            crate::domain::packages::service::PackagesService,
            crate::domain::catalogs::service::CatalogsService,
            PinnedRequirements(crate::catalog_resolver(crate::fixtures::contract::QuietKit)),
        );
        let manifest = ManifestFile {
            path: FilePath::from("package.json".to_owned()),
            text: ManifestText::from(
                r#"{"workspaces":["packages/*"],"dependencies":{"lib":"*"}}"#.to_owned(),
            ),
        };
        for member in ["packages/a/package.json", "packages/b/package.json"] {
            let workspace = linked
                .declared(ManifestRequest {
                    manifest: &manifest,
                    candidates: &[FilePath::from(member.to_owned())],
                })
                .expect("valid manifest");
            assert_eq!(workspace.members, [ManifestPath(member.into())]);
            assert_eq!(
                workspace
                    .requirements
                    .first()
                    .map(|each| each.spec.0.as_ref()),
                Some("1.2.3")
            );
        }
        Ok(())
    });
}
