//! The rows the manifest relations must give for the project in `manifests/packages/`.
use super::contract;
use super::contract::{
    AnalyzedSourceExpectedRow, FilePackageExpectedRow, ManifestExpected,
    PackageDependencyExpectedRow, SourceDependencyExpectedRow, WorkspaceMemberExpectedRow,
};

/// The manifest rows the project must give, as the manifests contract compares them.
const ANALYZED: &[AnalyzedSourceExpectedRow] = &[
    AnalyzedSourceExpectedRow {
        path: contract::file("app/src/lib.rs"),
    },
    AnalyzedSourceExpectedRow {
        path: contract::file("app/src/util.rs"),
    },
    AnalyzedSourceExpectedRow {
        path: contract::file("app/tests/smoke.rs"),
    },
    AnalyzedSourceExpectedRow {
        path: contract::file("support/src/lib.rs"),
    },
    AnalyzedSourceExpectedRow {
        path: contract::file("tool/src/lib.rs"),
    },
];

const DEPENDENCIES: &[PackageDependencyExpectedRow] = &[
    PackageDependencyExpectedRow {
        source: contract::file("app/Cargo.toml"),
        target: contract::file(""),
        binding: contract::name("followed"),
        package: contract::name("followed"),
        kind: contract::name("normal"),
        condition: contract::name(""),
        optional: false,
        origin: contract::name("git"),
        requirement: contract::name(""),
        exact: false,
        branch: contract::name("main"),
        tag: contract::name(""),
        revision: contract::name(""),
        interpreter: contract::name(""),
        catalog: contract::name(""),
        replacement: contract::name(""),
    },
    PackageDependencyExpectedRow {
        source: contract::file("app/Cargo.toml"),
        target: contract::file(""),
        binding: contract::name("shared"),
        package: contract::name("shared"),
        kind: contract::name("normal"),
        condition: contract::name(""),
        optional: false,
        origin: contract::name("git"),
        requirement: contract::name(""),
        exact: false,
        branch: contract::name(""),
        tag: contract::name("v1.0.0"),
        revision: contract::name(""),
        interpreter: contract::name(""),
        catalog: contract::name("workspace = true"),
        replacement: contract::name(""),
    },
    PackageDependencyExpectedRow {
        source: contract::file("app/Cargo.toml"),
        target: contract::file("support/Cargo.toml"),
        binding: contract::name("helper"),
        package: contract::name("support"),
        kind: contract::name("normal"),
        condition: contract::name(""),
        optional: true,
        origin: contract::name("path"),
        requirement: contract::name("0.1"),
        exact: false,
        branch: contract::name(""),
        tag: contract::name(""),
        revision: contract::name(""),
        interpreter: contract::name(""),
        catalog: contract::name(""),
        replacement: contract::name(""),
    },
    PackageDependencyExpectedRow {
        source: contract::file("app/Cargo.toml"),
        target: contract::file(""),
        binding: contract::name("remote"),
        package: contract::name("remote"),
        kind: contract::name("normal"),
        condition: contract::name(""),
        optional: false,
        origin: contract::name("git"),
        requirement: contract::name(""),
        exact: false,
        branch: contract::name(""),
        tag: contract::name(""),
        revision: contract::name("0123456"),
        interpreter: contract::name(""),
        catalog: contract::name(""),
        replacement: contract::name(""),
    },
    PackageDependencyExpectedRow {
        source: contract::file("app/Cargo.toml"),
        target: contract::file("tool/Cargo.toml"),
        binding: contract::name("tool"),
        package: contract::name("tool"),
        kind: contract::name("build"),
        condition: contract::name("cfg(unix)"),
        optional: false,
        origin: contract::name("path"),
        requirement: contract::name(""),
        exact: false,
        branch: contract::name(""),
        tag: contract::name(""),
        revision: contract::name(""),
        interpreter: contract::name(""),
        catalog: contract::name(""),
        replacement: contract::name(""),
    },
    PackageDependencyExpectedRow {
        source: contract::file("app/Cargo.toml"),
        target: contract::file("tool/Cargo.toml"),
        binding: contract::name("tool"),
        package: contract::name("tool"),
        kind: contract::name("dev"),
        condition: contract::name(""),
        optional: false,
        origin: contract::name("path"),
        requirement: contract::name("=0.1.0"),
        exact: true,
        branch: contract::name(""),
        tag: contract::name(""),
        revision: contract::name(""),
        interpreter: contract::name(""),
        catalog: contract::name(""),
        replacement: contract::name(""),
    },
];

const SOURCES: &[SourceDependencyExpectedRow] = &[
    SourceDependencyExpectedRow {
        source: contract::file("app/src/lib.rs"),
        target: contract::file("app/src/util.rs"),
        span: contract::span((4, 5), (4, 17)),
        written: contract::name("util::double"),
    },
    // A `use` of the file shadows the dependency of the same name: `helper::double` in `shadow` is `crate::util::double`.
    SourceDependencyExpectedRow {
        source: contract::file("app/src/lib.rs"),
        target: contract::file("app/src/util.rs"),
        span: contract::span((12, 9), (12, 30)),
        written: contract::name("crate::utilashelper"),
    },
    SourceDependencyExpectedRow {
        source: contract::file("app/src/lib.rs"),
        target: contract::file("app/src/util.rs"),
        span: contract::span((13, 29), (13, 43)),
        written: contract::name("helper::double"),
    },
    // The renamed package's own name (`support::ready`) and the dev- and build-dependency `tool` from the library name nothing.
    SourceDependencyExpectedRow {
        source: contract::file("app/src/lib.rs"),
        target: contract::file("support/src/lib.rs"),
        span: contract::span((7, 17), (7, 30)),
        written: contract::name("helper::ready"),
    },
    // Unit-test code under `#[cfg(test)]` names the dev-dependency; `helper::Error` beside `use std::fmt as helper` names nothing.
    SourceDependencyExpectedRow {
        source: contract::file("app/src/lib.rs"),
        target: contract::file("tool/src/lib.rs"),
        span: contract::span((23, 21), (23, 32)),
        written: contract::name("tool::ready"),
    },
    // A test target names its dev-dependency.
    SourceDependencyExpectedRow {
        source: contract::file("app/tests/smoke.rs"),
        target: contract::file("tool/src/lib.rs"),
        span: contract::span((1, 17), (1, 28)),
        written: contract::name("tool::ready"),
    },
];

const FILE_PACKAGES: &[FilePackageExpectedRow] = &[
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
        path: contract::file("app/src/util.rs"),
        package: contract::file("app/Cargo.toml"),
    },
    FilePackageExpectedRow {
        path: contract::file("app/tests/smoke.rs"),
        package: contract::file("app/Cargo.toml"),
    },
    FilePackageExpectedRow {
        path: contract::file("support/Cargo.toml"),
        package: contract::file("support/Cargo.toml"),
    },
    FilePackageExpectedRow {
        path: contract::file("support/src/lib.rs"),
        package: contract::file("support/Cargo.toml"),
    },
    FilePackageExpectedRow {
        path: contract::file("tool/Cargo.toml"),
        package: contract::file("tool/Cargo.toml"),
    },
    FilePackageExpectedRow {
        path: contract::file("tool/src/lib.rs"),
        package: contract::file("tool/Cargo.toml"),
    },
];

const MEMBERS: &[WorkspaceMemberExpectedRow] = &[
    WorkspaceMemberExpectedRow {
        workspace: contract::file("Cargo.toml"),
        package: contract::file("app/Cargo.toml"),
    },
    WorkspaceMemberExpectedRow {
        workspace: contract::file("Cargo.toml"),
        package: contract::file("support/Cargo.toml"),
    },
    WorkspaceMemberExpectedRow {
        workspace: contract::file("Cargo.toml"),
        package: contract::file("tool/Cargo.toml"),
    },
];

pub(super) fn expected() -> ManifestExpected {
    ManifestExpected::of("packages")
        .rows(ANALYZED)
        .rows(DEPENDENCIES)
        .rows(SOURCES)
        .rows(FILE_PACKAGES)
        .rows(MEMBERS)
}
