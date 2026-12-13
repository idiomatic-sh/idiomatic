//! The pnpm adapter runs the manifest reading port's shared cases.
use super::adapter::ManifestReadingPnpmAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::packages::types::ManifestPath;
use crate::domain::packages::types::{PackageName, Version};
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::fixtures::fake::{Relocated, SelectedCatalog};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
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
            adapter.declared(ManifestRequest {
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
        // The same linked adapter must expand globs against only the current request.
        let manifest = ManifestFile {
            path: FilePath::from("pnpm-workspace.yaml".to_owned()),
            text: ManifestText::from("packages: ['packages/*']".to_owned()),
        };
        for member in ["packages/a/package.json", "packages/b/package.json"] {
            let workspace = adapter
                .declared(ManifestRequest {
                    manifest: &manifest,
                    candidates: &[FilePath::from(member.to_owned())],
                })
                .expect("valid workspace");
            assert_eq!(workspace.members, [ManifestPath(member.into())]);
        }
        selected_policies();
        Ok(())
    });
}

/// Exercise the reader with alternative policies using the real parser.
fn selected_policies() {
    let adapter = ManifestReadingPnpmAdapter::new(
        crate::fixtures::contract::QuietKit,
        Relocated,
        SelectedCatalog,
    );
    let declared = adapter
        .declared(ManifestRequest {
            manifest: &ManifestFile {
                path: FilePath::from("pnpm-workspace.yaml".to_owned()),
                text: ManifestText::from(
                    "packages: ['packages/*']\ncatalog: {lib: '1'}".to_owned(),
                ),
            },
            candidates: &[FilePath::from(
                "selected/packages/a/package.json".to_owned(),
            )],
        })
        .expect("valid manifest");
    assert_eq!(
        declared.members,
        [ManifestPath("selected/packages/a/package.json".into())]
    );
    assert_eq!(
        declared
            .catalogs
            .default
            .0
            .get(&PackageName("selected".into())),
        Some(&Version("1".into()))
    );
}
