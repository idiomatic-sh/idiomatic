//! Relative configuration paths normalize segments before package ownership.

use super::interface::{AssemblePackages as _, Packages as _};
use super::types::{Declared, Fact, ManifestPath, Package, PackageName};
use crate::cases::{Case, CaseName, Expect, Word, run};
use std::borrow::Cow;

#[derive(Clone)]
struct KeepPrimary;

impl super::interface::CombineDeclarations for KeepPrimary {
    fn combined(&self, left: Declared, _: Declared) -> Declared {
        left
    }
}

#[derive(Clone, Copy)]
enum Scenario {
    Relative(&'static str, &'static str),
    SecondaryManifest,
}
type Input = Scenario;

#[derive(Debug, PartialEq, Eq)]
enum Observed {
    Path(Cow<'static, str>),
    Members { merged: usize, primary: usize },
}
type Value = Observed;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("sibling_reference"),
        word: Word::Succeeds,
        input: || Input::Relative("packages/util", "../core/tsconfig.json"),
        expect: Expect::Value(Observed::Path(Cow::Borrowed("packages/core/tsconfig.json"))),
    },
    Case {
        name: CaseName("current_directory_reference"),
        word: Word::Succeeds,
        input: || Input::Relative("packages/core", "./tsconfig.json"),
        expect: Expect::Value(Observed::Path(Cow::Borrowed("packages/core/tsconfig.json"))),
    },
    Case {
        name: CaseName("selected_combiner_controls_workspace_members_from_secondary_manifests"),
        word: Word::Succeeds,
        input: || Input::SecondaryManifest,
        expect: Expect::Value(Observed::Members {
            merged: 1,
            primary: 0,
        }),
    },
];

fn subject(input: Input) -> Value {
    let Input::Relative(base, path) = input else {
        return selected_combiner_controls_workspace_members();
    };
    let normalized = crate::fixtures::packages()
        .relative(
            super::types::Directory(base),
            super::types::RepositoryPath(path),
        )
        .0;
    Observed::Path(Cow::Owned(AsRef::<str>::as_ref(&normalized).to_owned()))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    // Secondary configuration can precede its package. A configuration alone
    // must never create a package for a missing manifest.
    let assembler = crate::fixtures::packages().assembler();
    let manifest = ManifestPath("app/package.json".into());
    let reference = ManifestPath("lib/tsconfig.json".into());
    let name = PackageName("app".into());
    let config = Fact {
        manifest: ManifestPath("app/tsconfig.json".into()),
        about: manifest.clone(),
        declared: Declared {
            references: vec![reference.clone()],
            ..Declared::default()
        },
    };
    assert_eq!(assembler.assembled(vec![config.clone()]), []);
    let own = Fact {
        manifest: manifest.clone(),
        about: manifest.clone(),
        declared: Declared {
            name: Some(name.clone()),
            ..Declared::default()
        },
    };
    let primary_only = crate::PackagesService::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::SymbolTableService,
        KeepPrimary,
    )
    .assembler();
    assert_eq!(
        primary_only.assembled(vec![config.clone(), own.clone()]),
        [Package {
            manifest: manifest.clone(),
            declared: own.declared.clone(),
        }]
    );
    assert_eq!(
        assembler.assembled(vec![config, own]),
        [Package {
            manifest,
            declared: Declared {
                name: Some(name),
                references: vec![reference],
                ..Declared::default()
            }
        }]
    );
}

fn selected_combiner_controls_workspace_members() -> Value {
    use crate::fixtures::contract::QuietKit;
    use crate::fixtures::projects::{project, request};
    use crate::fixtures::workspaces::PNPM_MEMBERS;
    use ryo_language::project::interface::ProjectUseCase as _;
    let primary = crate::build_project(
        QuietKit,
        crate::PackagesService::new(QuietKit, ryo_language::SymbolTableService, KeepPrimary),
        core::convert::identity,
    );
    request(PNPM_MEMBERS, vec![ryo_language::Relation::WorkspaceMember]).with_request(|input| {
        let merged = project().resolve(input).expect("merge workspace");
        let kept = primary.resolve(input).expect("primary only");
        let packages = crate::fixtures::packages();
        Observed::Members {
            merged: packages
                .members(input.files, &merged.derived.packages)
                .len(),
            primary: packages.members(input.files, &kept.derived.packages).len(),
        }
    })
}
