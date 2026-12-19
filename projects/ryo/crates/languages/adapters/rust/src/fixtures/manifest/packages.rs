//! The rows the manifest relations must give for the project in `manifests/packages/`.
use super::super::contract;
use super::super::contract::{
    AnalyzedSourceExpectedRow, FilePackageExpectedRow, ManifestExpected,
    PackageDependencyExpectedRow, SourceDependencyExpectedRow, WorkspaceMemberExpectedRow,
};

/// The manifest rows the project must give, as the manifests contract compares them.
pub(super) fn expected() -> ManifestExpected {
    let app = contract::file("app/src/lib.rs");
    let util = contract::file("app/src/util.rs");
    let smoke = contract::file("app/tests/smoke.rs");
    let support = contract::file("support/src/lib.rs");
    let tool = contract::file("tool/src/lib.rs");
    let workspace = contract::file("Cargo.toml");
    let application = contract::file("app/Cargo.toml");
    let tools = contract::file("tool/Cargo.toml");
    let helper = contract::file("support/Cargo.toml");
    let analyzed = [app, util, smoke, support, tool].map(|path| AnalyzedSourceExpectedRow { path });
    let dependency = |package| PackageDependencyExpectedRow {
        source: application,
        target: contract::file(""),
        binding: contract::name(package),
        package: contract::name(package),
        kind: contract::name("normal"),
        condition: contract::name(""),
        optional: false,
        origin: contract::name("git"),
        requirement: contract::name(""),
        exact: false,
        branch: contract::name(""),
        tag: contract::name(""),
        revision: contract::name(""),
        interpreter: contract::name(""),
        catalog: contract::name(""),
        replacement: contract::name(""),
    };
    let mut followed = dependency("followed");
    followed.branch = contract::name("main");
    let mut shared = dependency("shared");
    shared.tag = contract::name("v1.0.0");
    shared.catalog = contract::name("workspace = true");
    let mut local = dependency("support");
    local.binding = contract::name("helper");
    local.target = helper;
    local.optional = true;
    local.origin = contract::name("path");
    local.requirement = contract::name("0.1");
    let mut remote = dependency("remote");
    remote.revision = contract::name("0123456");
    let mut dev = dependency("tool");
    dev.target = tools;
    dev.origin = contract::name("path");
    let mut build = dev;
    build.kind = contract::name("build");
    build.condition = contract::name("cfg(unix)");
    dev.kind = contract::name("dev");
    dev.requirement = contract::name("=0.1.0");
    dev.exact = true;
    let dependencies = [followed, shared, local, remote, build, dev];
    let source = |from, to, start, end, text| SourceDependencyExpectedRow {
        source: from,
        target: to,
        span: contract::span(start, end),
        written: contract::name(text),
    };
    let sources = [
        source(app, util, (4, 5), (4, 17), "util::double"),
        source(app, util, (12, 9), (12, 30), "crate::utilashelper"),
        source(app, util, (13, 29), (13, 43), "helper::double"),
        source(app, support, (7, 17), (7, 30), "helper::ready"),
        source(app, tool, (23, 21), (23, 32), "tool::ready"),
        source(smoke, tool, (1, 17), (1, 28), "tool::ready"),
    ];
    let file_packages = [
        (workspace, workspace),
        (application, application),
        (app, application),
        (util, application),
        (smoke, application),
        (helper, helper),
        (support, helper),
        (tools, tools),
        (tool, tools),
    ]
    .map(|(path, package)| FilePackageExpectedRow { path, package });
    let members = [application, helper, tools]
        .map(|package| WorkspaceMemberExpectedRow { workspace, package });
    ManifestExpected::of("packages")
        .rows(&analyzed)
        .rows(&dependencies)
        .rows(&sources)
        .rows(&file_packages)
        .rows(&members)
}
