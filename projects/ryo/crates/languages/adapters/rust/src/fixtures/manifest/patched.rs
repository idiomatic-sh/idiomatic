//! The rows the manifest relations must give for the project in `manifests/patched/`: `app` depends on `y` by version, which the
//! workspace's `[patch]` puts in `y`'s directory.
use super::super::contract;
use super::super::contract::{
    AnalyzedSourceExpectedRow, FilePackageExpectedRow, ManifestExpected,
    PackageDependencyExpectedRow, WorkspaceMemberExpectedRow,
};

/// The manifest rows the project must give, as the manifests contract compares them.
pub(super) fn expected() -> ManifestExpected {
    ManifestExpected::of("patched")
        .rows(&[
            AnalyzedSourceExpectedRow {
                path: contract::file("app/src/lib.rs"),
            },
            AnalyzedSourceExpectedRow {
                path: contract::file("y/src/lib.rs"),
            },
        ])
        .rows(&[PackageDependencyExpectedRow {
            source: contract::file("app/Cargo.toml"),
            target: contract::file("y/Cargo.toml"),
            binding: contract::name("y"),
            package: contract::name("y"),
            kind: contract::name("normal"),
            condition: contract::name(""),
            optional: false,
            origin: contract::name("registry"),
            requirement: contract::name("0.1"),
            exact: false,
            branch: contract::name(""),
            tag: contract::name(""),
            revision: contract::name(""),
            interpreter: contract::name(""),
            catalog: contract::name(""),
            replacement: contract::name("y"),
        }])
        .rows(&[
            FilePackageExpectedRow {
                path: contract::file("Cargo.lock"),
                package: contract::file("Cargo.toml"),
            },
            FilePackageExpectedRow {
                path: contract::file("Cargo.toml"),
                package: contract::file("Cargo.toml"),
            },
            FilePackageExpectedRow {
                path: contract::file("app/Cargo.toml"),
                package: contract::file("app/Cargo.toml"),
            },
            FilePackageExpectedRow {
                path: contract::file("app/src/lib.rs"),
                package: contract::file("app/Cargo.toml"),
            },
            FilePackageExpectedRow {
                path: contract::file("y/Cargo.toml"),
                package: contract::file("y/Cargo.toml"),
            },
            FilePackageExpectedRow {
                path: contract::file("y/src/lib.rs"),
                package: contract::file("y/Cargo.toml"),
            },
        ])
        .rows(&[
            WorkspaceMemberExpectedRow {
                workspace: contract::file("Cargo.toml"),
                package: contract::file("app/Cargo.toml"),
            },
            WorkspaceMemberExpectedRow {
                workspace: contract::file("Cargo.toml"),
                package: contract::file("y/Cargo.toml"),
            },
        ])
}
