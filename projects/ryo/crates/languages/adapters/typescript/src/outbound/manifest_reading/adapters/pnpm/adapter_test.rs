//! The pnpm adapter runs the manifest reading port's shared cases.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{ManifestPath, PackageName, Version};
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::fixtures::fake::{Relocated, SelectedCatalog};
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;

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
    cases::run(CASES, Word::Succeeds, |()| {
        let adapter = super::factory::new(
            QuietKit,
            crate::fixtures::contracts::packages(),
            crate::fixtures::contracts::catalogs(),
        );
        crate::outbound::manifest_reading::fixtures::contract::check(&adapter);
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
    let adapter = super::factory::new(
        QuietKit,
        Relocated(crate::fixtures::contracts::packages()),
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
