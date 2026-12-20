//! Relative configuration paths normalize segments before package ownership.
use super::interface::{
    CombineDeclarationsServicePort, PackagesServicePort, RelativePathsServicePort as _,
};
use super::types::{
    Declared, Dependency, Diagnosed, Directory, Fact, ManifestPath, Package, PackageName,
    PackageProjection, PackageSet, PackageView, ReadAs, RepositoryPath, Requirement, Stage,
    Version,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::FilePackageRow;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::Optionality;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::WorkspaceMemberRow;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::Refused;

use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;
use std::sync::{Arc, Mutex};

mod classification;
mod paths;

#[derive(Clone)]
struct KeepPrimary;

impl CombineDeclarationsServicePort for KeepPrimary {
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
    super::factory::new(QuietKit, crate::domain::manifests::factory::new(QuietKit))
        .relative(Directory(base), RepositoryPath(path))
        .0
        .as_ref()
        == expected
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    check(&super::factory::new(
        QuietKit,
        crate::domain::manifests::factory::new(QuietKit),
    ));
    project_uses_the_selected_declaration_policy();
}

/// Check assembly and the borrowed projections consumed by manifest readers.
fn check(service: &impl PackagesServicePort) {
    // Secondary configuration can precede its package. A configuration alone
    // must never create a package for a missing manifest.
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
    assert!(service.assembled(vec![config.clone()].into()).is_empty());
    let own = Fact {
        manifest: manifest.clone(),
        about: manifest.clone(),
        declared: Declared {
            name: Some(name.clone()),
            ..Declared::default()
        },
    };
    let primary_only = super::factory::new(QuietKit, KeepPrimary);
    assert_eq!(
        primary_only
            .assembled(vec![config.clone(), own.clone()].into())
            .as_slice(),
        [Package {
            manifest: manifest.clone(),
            declared: own.declared.clone(),
        }]
    );
    let expected = [Package {
        manifest,
        declared: Declared {
            name: Some(name),
            references: vec![reference],
            ..Declared::default()
        },
    }];
    assert_eq!(
        service.assembled(vec![config, own].into()).as_slice(),
        expected
    );
    check_projections(service);
}

/// Published assembly point shared with manifest replay.
const ASSEMBLED: &str = "ryo_typescript::domain::packages::service::PackageAssembler.assembled";
/// Project decision about decoding and linking source notes.
const DEMAND: &str = "ryo_typescript::domain::manifests::service::ManifestsService.links_demand";

/// Decoding a single file's stored source notes.
const NOTE: &str =
    "ryo_typescript::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in";
/// Linking all decoded imports in the project.
const LINK: &str = "ryo_typescript::domain::links::service::LinksService.linked";

/// Track assembly and every source-link phase on the project recorder.
#[derive(Clone, Default)]
struct AssemblyTrace(Arc<Mutex<Vec<&'static str>>>);

impl Instruments for AssemblyTrace {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _: &[MeasurementCount]) {
        let point = <&str>::from(start);
        if matches!(point, ASSEMBLED | DEMAND | NOTE | LINK) {
            self.0.lock().expect("assembly trace").push(point);
        }
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Resolve the same npm and pnpm manifests through the production project reader.
fn workspace_members(declarations: impl CombineDeclarationsServicePort) -> Vec<ManifestPath> {
    let trace = AssemblyTrace::default();
    let project = crate::factory::project_reader(
        trace.clone(),
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(trace.clone()),
            context: ryo_language::author::concepts::project_context::factory::new(trace.clone()),
        },
        crate::domain::manifests::factory::new(trace.clone()),
        super::factory::new(trace.clone(), declarations),
    );
    let request = crate::fixtures::manifest::request(
        crate::fixtures::project::PNPM_MEMBERS,
        vec![ryo_language::Relation::WorkspaceMember],
    );
    let resolved = request
        .with_request(|req| {
            assert_eq!(
                req.notes.len(),
                crate::fixtures::project::PNPM_MEMBERS.len()
            );
            project.resolve(req)
        })
        .expect("valid workspace");
    assert_eq!(
        *trace.0.lock().expect("assembly trace"),
        [ASSEMBLED, DEMAND]
    );
    assert_eq!(resolved.refused, []);

    // Exercise both skipped phases on the same project and recorder.
    let sources = crate::fixtures::manifest::request(
        &[
            ("app.ts", "import './lib';"),
            ("lib.ts", "export const value = 1;"),
        ],
        vec![ryo_language::Relation::SourceDependency],
    );
    let linked = sources
        .with_request(|req| project.resolve(req))
        .expect("linked sources");
    assert_eq!(
        *trace.0.lock().expect("assembly trace"),
        [ASSEMBLED, DEMAND, ASSEMBLED, DEMAND, NOTE, NOTE, LINK]
    );
    let [import] = linked.derived.dependencies.as_slice() else {
        panic!("expected a single import from app.ts to lib.ts");
    };
    assert_eq!(import.source, FileId::from(0_u32));
    assert_eq!(import.target, FileId::from(1_u32));

    resolved
        .derived
        .packages
        .entries
        .into_iter()
        .find(|package| package.manifest.0.as_ref() == "package.json")
        .expect("root manifest")
        .declared
        .members
}

/// Changing the merge policy changes exactly which workspace members survive.
fn project_uses_the_selected_declaration_policy() {
    assert_eq!(
        workspace_members(crate::domain::manifests::factory::new(QuietKit)),
        [ManifestPath("packages/a/package.json".into())]
    );
    assert_eq!(workspace_members(KeepPrimary), []);
}

/// Compare all four projections on one resolved workspace containing a refusal.
fn check_projections(service: &impl PackagesServicePort) {
    let files = ["package.json", "lib/package.json", "bad/package.json"]
        .map(|path| FilePath::from(path.to_owned()));
    let root = ManifestPath("package.json".into());
    let lib = ManifestPath("lib/package.json".into());
    let name = PackageName("library".into());
    let refused = Refused {
        path: files[2].clone(),
        reason: ToolMessage::from("unexpected token".to_owned()),
    };
    let packages = PackageSet {
        entries: service
            .assembled(
                vec![
                    Fact {
                        manifest: root.clone(),
                        about: root,
                        declared: Declared {
                            members: vec![lib.clone()],
                            references: vec![lib.clone()],
                            ..Declared::default()
                        },
                    },
                    Fact {
                        manifest: lib.clone(),
                        about: lib,
                        declared: Declared {
                            name: Some(name.clone()),
                            ..Declared::default()
                        },
                    },
                ]
                .into(),
            )
            .0,
        refused: vec![refused.clone()],
    };
    let view = PackageView {
        packages: &packages,
        files: &files,
    };
    let root_id = FileId::from(0_u32);
    let lib_id = FileId::from(1_u32);
    let bad_id = FileId::from(2_u32);
    assert_eq!(
        Vec::<WorkspaceMemberRow>::from(view),
        [WorkspaceMemberRow {
            workspace: root_id,
            package: lib_id
        }]
    );
    assert_eq!(
        Vec::<FilePackageRow>::from(view),
        [
            FilePackageRow {
                path: root_id,
                package: root_id
            },
            FilePackageRow {
                path: lib_id,
                package: lib_id
            },
            FilePackageRow {
                path: bad_id,
                package: root_id
            },
        ]
    );
    assert_eq!(
        Vec::<Diagnosed>::from(view),
        [Diagnosed {
            file: bad_id,
            read_as: ReadAs("package.json".into()),
            stage: Stage::Parse,
            reason: refused.reason.clone(),
        }]
    );
    assert_eq!(
        PackageProjection::from(view),
        PackageProjection {
            refused: vec![refused],
            rows: vec![Dependency {
                source: root_id,
                target: lib_id,
                replacement: Version("".into()),
                requirement: Requirement {
                    binding: name.clone(),
                    package: name,
                    target: None,
                    kind: DependencyKind::Normal,
                    optional: Optionality::Required,
                    origin: DependencyOrigin::Path,
                    catalog: None,
                    spec: Version("".into()),
                    written_catalog: Version("".into()),
                },
            }],
        }
    );
}
