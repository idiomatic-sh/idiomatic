//! The npm adapter runs the manifest reading port's shared cases.
use super::adapter::ManifestReadingNpmAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::catalogs::interface::{ReadRequirements, ResolveCatalogs as _};
use crate::domain::packages::types::{
    Binding, Containment, Directory, ManifestPath, Package, PackageName, PackageSet,
    RepositoryPath, Requirement, Spec, Version,
};
use crate::outbound::manifest_reading::fixtures::contract::check;
use crate::outbound::manifest_reading::fixtures::fake::{Relocated, SelectedCatalog};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{DependencyKind, FilePath, ManifestFile, ManifestText, Optionality};

/// Make substitutions observable in the declarations produced by the reader.
#[derive(Clone, Copy)]
struct PinnedRequirements<R>(R);
impl<R: ReadRequirements> ReadRequirements for PinnedRequirements<R> {
    fn requirement(
        &self,
        base: Directory<'_>,
        binding: Binding<'_>,
        spec: Spec<'_>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> Requirement {
        let value = if spec.0 == "catalog:" {
            spec
        } else {
            Spec("1.2.3")
        };
        self.0.requirement(base, binding, value, kind, optional)
    }
}

/// Treat a separate configuration directory as part of this workspace.
struct SharedCatalog;
impl crate::domain::packages::interface::PackageLocations for SharedCatalog {
    fn directory<'a>(&self, _path: RepositoryPath<'a>) -> Directory<'a> {
        Directory("shared")
    }
    fn within(&self, directory: Directory<'_>, _path: RepositoryPath<'_>) -> Containment {
        if directory.0 == "shared" {
            Containment::Inside
        } else {
            Containment::Outside
        }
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
            crate::domain::catalogs::types::RequirementReader {
                packages: crate::domain::packages::service::PackagesService,
            },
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
        let requirements = PinnedRequirements(crate::domain::catalogs::types::RequirementReader {
            packages: crate::domain::packages::service::PackagesService,
        });
        let linked = ManifestReadingNpmAdapter::new(
            crate::fixtures::contract::QuietKit,
            crate::domain::packages::service::PackagesService,
            crate::domain::catalogs::service::CatalogsService,
            requirements,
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
        let reference = ManifestFile {
            path: FilePath::from("app/package.json".to_owned()),
            text: ManifestText::from(r#"{"dependencies":{"lib":"catalog:"}}"#.to_owned()),
        };
        let package = linked
            .declared(ManifestRequest {
                manifest: &reference,
                candidates: &[],
            })
            .expect("catalog reference");
        let mut shared = read("{}").expect("empty package");
        let _previous = shared
            .catalogs
            .default
            .0
            .insert(PackageName("lib".into()), Version("2.0.0".into()));
        let mut packages = PackageSet {
            entries: vec![
                Package {
                    manifest: ManifestPath("config/package.json".into()),
                    declared: shared,
                },
                Package {
                    manifest: ManifestPath("app/package.json".into()),
                    declared: package,
                },
            ],
            refused: Vec::new(),
        };
        let resolver = crate::domain::catalogs::types::CatalogResolver {
            requirements,
            instruments: crate::fixtures::contract::QuietKit,
            packages: SharedCatalog,
        };
        let rejected = resolver.resolved(&mut packages);
        assert!(rejected.is_empty(), "{rejected:?}");
        let dependency = packages
            .entries
            .last()
            .and_then(|each| each.declared.requirements.first())
            .expect("dependency requirement");
        assert_eq!(dependency.spec.0.as_ref(), "1.2.3");
        assert_eq!(dependency.written_catalog.0.as_ref(), "catalog:");
        selected_policies();
        Ok(())
    });
}

/// Exercise the reader with alternative policies using the real parser.
fn selected_policies() {
    let adapter = ManifestReadingNpmAdapter::new(
        crate::fixtures::contract::QuietKit,
        Relocated,
        SelectedCatalog,
        crate::domain::catalogs::types::RequirementReader {
            packages: Relocated,
        },
    );
    let text = r#"{
        "workspaces":["packages/*"],
        "overrides":{"lib":"1"},
        "dependencies":{"lib":"file:dep"}
    }"#;
    let declared = adapter
        .declared(ManifestRequest {
            manifest: &ManifestFile {
                path: FilePath::from("package.json".to_owned()),
                text: ManifestText::from(text.to_owned()),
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
        declared.overrides.get(&PackageName("selected".into())),
        Some(&Version("1".into()))
    );
    assert_eq!(
        declared
            .requirements
            .first()
            .expect("local dependency")
            .target,
        Some(ManifestPath("selected/dep/package.json".into()))
    );
}
