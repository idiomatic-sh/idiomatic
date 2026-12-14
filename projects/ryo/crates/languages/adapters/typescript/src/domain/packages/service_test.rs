//! Relative configuration paths normalize segments before package ownership.

use super::interface::{PackagesServicePort as _, RelativePathsServicePort as _};
use super::types::{Declared, Fact, ManifestPath, Package, PackageName};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;

#[derive(Clone)]
struct KeepPrimary;

impl super::interface::CombineDeclarationsServicePort for KeepPrimary {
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
    let assembler = super::factory::new(QuietKit, crate::domain::manifests::factory::new(QuietKit));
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
    let primary_only = super::factory::new(QuietKit, KeepPrimary);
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

/// Published assembly point shared with manifest replay.
const ASSEMBLED: &str = "ryo_typescript::domain::packages::service::PackageAssembler.assembled";
/// Project decision about decoding and linking source notes.
const DEMAND: &str = "ryo_typescript::domain::manifests::service::ManifestsService.links_demand";

/// Track assembly and every source-link phase on the project recorder.
#[derive(Clone, Default)]
struct AssemblyTrace(std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>);

impl ryo_language::Instruments for AssemblyTrace {
    type Start = ryo_language::PointName;

    fn enter(&self, point: ryo_language::PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _: &[ryo_language::MeasurementCount]) {
        let point = <&str>::from(start);
        if matches!(
            point,
            ASSEMBLED
                | DEMAND
                | "ryo_typescript::domain::links::service::LinkResolver.linked"
                | "ryo_typescript::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in"
        ) {
            self.0.lock().expect("assembly trace").push(point);
        }
    }

    fn outcome(&self, _: ryo_language::PointName, _: ryo_language::OutcomeName) {}
}

/// Resolve the same npm and pnpm manifests through the production project reader.
fn workspace_members(
    declarations: impl super::interface::CombineDeclarationsServicePort,
) -> Vec<ManifestPath> {
    use ryo_language::ProjectInputsServicePort as _;
    use ryo_language::project::interface::ProjectUseCase as _;

    let trace = AssemblyTrace::default();
    let project = crate::factory::build_project(
        trace.clone(),
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(trace.clone()).files(),
            context: ryo_language::factory::new(trace.clone()).context(),
        },
        crate::domain::manifests::factory::new(trace.clone()),
        super::factory::new(trace.clone(), declarations),
    );
    let request = crate::fixtures::projects::request(
        crate::fixtures::workspaces::PNPM_MEMBERS,
        vec![ryo_language::Relation::WorkspaceMember],
    );
    let resolved = request
        .with_request(|req| {
            assert_eq!(
                req.notes.len(),
                crate::fixtures::workspaces::PNPM_MEMBERS.len()
            );
            project.resolve(req)
        })
        .expect("valid workspace");
    assert_eq!(
        *trace.0.lock().expect("assembly trace"),
        [ASSEMBLED, DEMAND]
    );
    assert_eq!(resolved.refused, []);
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

#[test]
fn project_uses_the_selected_declaration_policy() {
    assert_eq!(
        workspace_members(crate::domain::manifests::factory::new(QuietKit)),
        [ManifestPath("packages/a/package.json".into())]
    );
    assert_eq!(workspace_members(KeepPrimary), []);
}
