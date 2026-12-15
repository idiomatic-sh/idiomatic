//! The rows the manifest relations must give for the project in `manifests/workspace/`.
use super::contract;
use super::contract::{
    AnalyzedSourceExpectedRow, FilePackageExpectedRow, ManifestDiagnosticExpectedRow,
    ManifestExpected, PackageDependencyExpectedRow, SourceDependencyExpectedRow,
    WorkspaceMemberExpectedRow,
};

/// Expected `package_dependency` rows for `manifests/workspace/`.
fn package_dependencies() -> [PackageDependencyExpectedRow; 4] {
    [
        PackageDependencyExpectedRow {
            source: contract::file("app/go.mod"),
            target: contract::file("libs/core/go.mod"),
            binding: contract::name("example.com/core"),
            package: contract::name("example.com/core"),
            kind: contract::name("normal"),
            condition: contract::name(""),
            optional: false,
            origin: contract::name("registry"),
            requirement: contract::name("v1.2.0"),
            exact: false,
            branch: contract::name(""),
            tag: contract::name(""),
            revision: contract::name(""),
            interpreter: contract::name(""),
            catalog: contract::name(""),
            replacement: contract::name(""),
        },
        PackageDependencyExpectedRow {
            source: contract::file("app/go.mod"),
            target: contract::file("libs/util/go.mod"),
            binding: contract::name("example.com/util"),
            package: contract::name("example.com/util"),
            kind: contract::name("normal"),
            condition: contract::name(""),
            optional: false,
            origin: contract::name("registry"),
            requirement: contract::name("v0.1.0"),
            exact: false,
            branch: contract::name(""),
            tag: contract::name(""),
            revision: contract::name(""),
            interpreter: contract::name(""),
            catalog: contract::name(""),
            replacement: contract::name(""),
        },
        PackageDependencyExpectedRow {
            source: contract::file("app/go.mod"),
            target: contract::file(""),
            binding: contract::name("github.com/other/lib"),
            package: contract::name("github.com/other/lib"),
            kind: contract::name("normal"),
            condition: contract::name(""),
            optional: false,
            origin: contract::name("registry"),
            requirement: contract::name("v1.0.0"),
            exact: false,
            branch: contract::name(""),
            tag: contract::name(""),
            revision: contract::name(""),
            interpreter: contract::name(""),
            catalog: contract::name(""),
            replacement: contract::name("github.com/fork/lib v1.0.1"),
        },
        PackageDependencyExpectedRow {
            source: contract::file("libs/core/go.mod"),
            target: contract::file("libs/util/go.mod"),
            binding: contract::name("example.com/util"),
            package: contract::name("example.com/util"),
            kind: contract::name("normal"),
            condition: contract::name(""),
            optional: false,
            origin: contract::name("path"),
            requirement: contract::name("v0.1.0"),
            exact: false,
            branch: contract::name(""),
            tag: contract::name(""),
            revision: contract::name(""),
            interpreter: contract::name(""),
            catalog: contract::name(""),
            replacement: contract::name("../util"),
        },
    ]
}

/// Expected `file_package` rows for `manifests/workspace/`.
fn file_packages() -> [FilePackageExpectedRow; 7] {
    [
        FilePackageExpectedRow {
            path: contract::file("app/go.mod"),
            package: contract::file("app/go.mod"),
        },
        FilePackageExpectedRow {
            path: contract::file("app/internal/greet/greet.go"),
            package: contract::file("app/go.mod"),
        },
        FilePackageExpectedRow {
            path: contract::file("app/main.go"),
            package: contract::file("app/go.mod"),
        },
        FilePackageExpectedRow {
            path: contract::file("libs/core/core.go"),
            package: contract::file("libs/core/go.mod"),
        },
        FilePackageExpectedRow {
            path: contract::file("libs/core/go.mod"),
            package: contract::file("libs/core/go.mod"),
        },
        FilePackageExpectedRow {
            path: contract::file("libs/util/go.mod"),
            package: contract::file("libs/util/go.mod"),
        },
        FilePackageExpectedRow {
            path: contract::file("libs/util/util.go"),
            package: contract::file("libs/util/go.mod"),
        },
    ]
}

/// The rows every manifest relation must give for the project in `manifests/workspace/`.
pub(super) fn expected() -> ManifestExpected {
    ManifestExpected::of("workspace")
        .rows(&[ManifestDiagnosticExpectedRow {
            file: contract::file("skip/go.mod"),
            span: contract::span((1, 1), (1, 1)),
            location_kind: contract::name("file-origin"),
            phase: contract::name("parse"),
            schema: contract::name("go-module"),
            code: contract::name("invalid-go-mod"),
            message: contract::name("the go.mod has no module directive"),
        }])
        .rows(&[
            AnalyzedSourceExpectedRow {
                path: contract::file("app/internal/greet/greet.go"),
            },
            AnalyzedSourceExpectedRow {
                path: contract::file("app/main.go"),
            },
            AnalyzedSourceExpectedRow {
                path: contract::file("libs/core/core.go"),
            },
            AnalyzedSourceExpectedRow {
                path: contract::file("libs/util/util.go"),
            },
        ])
        .rows(&[SourceDependencyExpectedRow {
            source: contract::file("app/main.go"),
            target: contract::file("app/internal/greet/greet.go"),
            span: contract::span((6, 2), (6, 34)),
            written: contract::name("\"example.com/app/internal/greet\""),
        }])
        .rows(&package_dependencies())
        .rows(&[
            WorkspaceMemberExpectedRow {
                workspace: contract::file("go.work"),
                package: contract::file("app/go.mod"),
            },
            WorkspaceMemberExpectedRow {
                workspace: contract::file("go.work"),
                package: contract::file("libs/core/go.mod"),
            },
            WorkspaceMemberExpectedRow {
                workspace: contract::file("go.work"),
                package: contract::file("libs/util/go.mod"),
            },
        ])
        .rows(&file_packages())
}
