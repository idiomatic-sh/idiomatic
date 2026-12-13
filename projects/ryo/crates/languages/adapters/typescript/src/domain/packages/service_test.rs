//! Relative configuration paths normalize segments before package ownership.

use super::interface::{AssemblePackages as _, RelativePaths as _};
use super::service::PackagesService;
use super::types::{Declared, Fact, ManifestPath, Package, PackageName};
use crate::cases::{Case, CaseName, Expect, Word, run};

struct KeepPrimary;

impl super::interface::CombineDeclarations for KeepPrimary {
    fn combined(&self, left: Declared, _: Declared) -> Declared {
        left
    }
}

type Input = (&'static str, &'static str, &'static str);
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("sibling_reference"),
        word: Word::Succeeds,
        input: || {
            (
                "packages/util",
                "../core/tsconfig.json",
                "packages/core/tsconfig.json",
            )
        },
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("current_directory_reference"),
        word: Word::Succeeds,
        input: || {
            (
                "packages/core",
                "./tsconfig.json",
                "packages/core/tsconfig.json",
            )
        },
        expect: Expect::Value(true),
    },
];

fn subject((base, path, expected): Input) -> Value {
    PackagesService
        .relative(
            super::types::Directory(base),
            super::types::RepositoryPath(path),
        )
        .0
        .as_ref()
        == expected
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    // Secondary configuration can precede its package. A configuration alone
    // must never create a package for a missing manifest.
    let assembler = super::types::PackageAssembler {
        declarations: PackagesService,
        instruments: crate::fixtures::contract::QuietKit,
    };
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
    let primary_only = super::types::PackageAssembler {
        declarations: KeepPrimary,
        instruments: crate::fixtures::contract::QuietKit,
    };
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
