//! The `dependencies` service's cases: a requirement is found by name, by the directory it names, or by the directory its manifest sends
//! the name to, and a requirement that names no package of the repository has no target; each says where its package comes from.
use super::interface::DependenciesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::ManifestFileMatch;
use crate::domain::packages::types::RefusalCauses;
use crate::domain::packages::types::{
    Checkout, Declared, Dependency, DependencyName, FilePlacement, Interpreter, ManifestPath,
    Marker, Naming, Normalized, Package, PackageLocation, PackageName, PackageSet, Parsed,
    Redirect, Reference, Replacement, Requirement, Revision, Specifier, Wired, Wiring,
    WorkspaceMembership, Written,
};
use crate::domain::patterns::types::PackageMemberships;
use crate::domain::patterns::types::{Directory, Pattern, PatternPart};
use crate::fixtures::contract::QuietKit;
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::Optionality;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::TermsServicePort as Terms;
use ryo_language::UnknownReason;
use ryo_language::author::types::FilePath;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One source the manifest gives the package: the directory it sends to (none when outside the repository), its marker and the tag of
/// a git repository it names (empty for none).
type Source = (Option<&'static str>, &'static str, &'static str);
/// Whether the package with the requirement is the root of its install, or a member of a workspace at the root.
#[derive(Clone, Copy, Debug)]
enum Holding {
    /// No workspace holds it.
    Alone,
    /// A workspace at the root holds it, and writes no overrides of its own.
    Member,
}

/// What a case gives: the requirement's text and reference, the redirects its manifest holds, the requirements its manifest lists
/// in `override-dependencies`, and whether a workspace holds it.
type Input = (
    &'static str,
    Option<&'static str>,
    &'static [Source],
    &'static [&'static str],
    Holding,
);
/// The target manifests it is found at (empty for none), each with where it comes from and its condition, joined.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_requirement_is_found_by_its_normalized_name"),
        word: Word::Succeeds,
        input: || ("Lib_One>=1", None, &[], &[], Holding::Alone),
        expect: Expect::Value("libs/one/pyproject.toml:Registry"),
    },
    Case {
        name: CaseName("a_requirement_on_a_package_outside_the_repository_has_no_target"),
        word: Word::Succeeds,
        input: || ("requests", None, &[], &[], Holding::Alone),
        expect: Expect::Value(":Registry"),
    },
    Case {
        name: CaseName("a_requirement_with_a_directory_is_found_there_whatever_it_is_called"),
        word: Word::Succeeds,
        input: || ("../x", Some("libs/two"), &[], &[], Holding::Alone),
        expect: Expect::Value("libs/two/pyproject.toml:Path"),
    },
    Case {
        name: CaseName("a_redirect_sends_a_name_to_a_directory"),
        word: Word::Succeeds,
        input: || {
            (
                "lib-one",
                None,
                &[(Some("libs/two"), "", "")],
                &[],
                Holding::Alone,
            )
        },
        expect: Expect::Value("libs/two/pyproject.toml:Path"),
    },
    Case {
        name: CaseName(
            "a_name_sent_outside_the_repository_has_no_target_whatever_a_package_of_it_is_called",
        ),
        word: Word::Succeeds,
        input: || ("lib-one", None, &[(None, "", "")], &[], Holding::Alone),
        expect: Expect::Value(":Path"),
    },
    Case {
        name: CaseName("each_conditional_source_is_an_edge_with_its_condition"),
        word: Word::Succeeds,
        input: || {
            (
                "lib-one",
                None,
                &[
                    (Some("libs/one"), "sys_platform == 'win32'", ""),
                    (Some("libs/two"), "sys_platform == 'linux'", ""),
                ],
                &[],
                Holding::Alone,
            )
        },
        expect: Expect::Value(
            "libs/one/pyproject.toml:Path ; sys_platform == 'win32',libs/two/pyproject.toml:Path ; sys_platform == 'linux'",
        ),
    },
    Case {
        name: CaseName("a_source_that_names_a_tag_of_a_git_repository_gives_it_to_the_requirement"),
        word: Word::Succeeds,
        input: || {
            (
                "lib-one",
                None,
                &[(None, "", "v1.0.0")],
                &[],
                Holding::Alone,
            )
        },
        expect: Expect::Value(":Path tag=v1.0.0"),
    },
    Case {
        name: CaseName("an_override_of_the_same_name_is_what_replaces_the_requirement"),
        word: Word::Succeeds,
        input: || {
            (
                "Lib_One>=1",
                None,
                &[],
                &["requests==2", "lib-one==2.0"],
                Holding::Alone,
            )
        },
        expect: Expect::Value("libs/one/pyproject.toml:Registry replaced by lib-one==2.0"),
    },
    Case {
        name: CaseName("a_members_own_override_is_not_applied_only_the_workspace_roots_is"),
        word: Word::Succeeds,
        input: || ("Lib_One>=1", None, &[], &["lib-one==2.0"], Holding::Member),
        expect: Expect::Value("libs/one/pyproject.toml:Registry"),
    },
    Case {
        name: CaseName("a_source_condition_joins_the_requirements_own"),
        word: Word::Succeeds,
        input: || {
            (
                "lib-one ; python_version >= '3.9'",
                None,
                &[(Some("libs/two"), "sys_platform == 'linux'", "")],
                &[],
                Holding::Alone,
            )
        },
        expect: Expect::Value(
            "libs/two/pyproject.toml:Path ; (python_version >= '3.9') and (sys_platform == 'linux')",
        ),
    },
];

/// A package named `name` in the directory of `manifest`.
fn named(manifest: &str, name: &str) -> Package {
    Package {
        manifest: ManifestPath(manifest.into()),
        declared: Declared {
            name: Naming::Named(PackageName(name.into())),
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: Vec::new(),
            sources: Vec::new(),
            overrides: Vec::new(),
        },
    }
}

fn subject((text, directory, redirects, overrides, holding): Input) -> Value {
    let mut app = match holding {
        Holding::Alone => named("pyproject.toml", "app"),
        Holding::Member => named("apps/app/pyproject.toml", "app"),
    };
    app.declared.requirements.push(Requirement {
        written: Written(text.into()),
        kind: DependencyKind::Normal,
        optional: Optionality::Required,
        reference: directory.map_or(Reference::Named, |each| {
            Reference::Located(PackageLocation(each.into()))
        }),
        origin: directory.map_or(DependencyOrigin::Registry, |_| DependencyOrigin::Path),
        specifier: crate::fixtures::contract::packages().specifier_of(&Written(text.into())),
        exact: Flag::Lowered,
        checkout: Checkout::default(),
        interpreter: Interpreter::default(),
    });
    app.declared.overrides = overrides
        .iter()
        .map(|each| Written((*each).into()))
        .collect();
    for (location, marker, tag) in redirects {
        app.declared.sources.push(Redirect {
            name: PackageName("lib_one".into()),
            location: location.map(|each| PackageLocation(each.into())),
            origin: DependencyOrigin::Path,
            marker: Marker((*marker).into()),
            checkout: Checkout {
                tag: Revision((*tag).into()),
                ..Checkout::default()
            },
        });
    }
    let packages = PackageSet {
        packages: vec![
            app,
            named("libs/one/pyproject.toml", "lib-one"),
            named("libs/two/pyproject.toml", "lib-two"),
        ]
        .into_iter()
        .chain(match holding {
            Holding::Alone => None,
            Holding::Member => {
                let mut root = named("pyproject.toml", "root");
                root.declared.members.push(Pattern("apps/*".into()));
                Some(root)
            }
        })
        .collect(),
        refused: Vec::new(),
    };
    let targets: Vec<String> = crate::fixtures::contract::dependencies()
        .dependencies_of(&packages)
        .into_iter()
        .map(|each| {
            let target = each.target.as_ref().map_or("", |target| &*target.0);
            // A tag and a replacement are shown only where there is one.
            let tag = if each.checkout.tag.0.is_empty() {
                String::new()
            } else {
                format!(" tag={}", each.checkout.tag.0)
            };
            let replacement = if each.replacement.0.is_empty() {
                String::new()
            } else {
                format!(" replaced by {}", each.replacement.0)
            };
            if each.condition.0.is_empty() {
                format!("{target}:{:?}{tag}{replacement}", each.origin)
            } else {
                format!(
                    "{target}:{:?} ; {}{tag}{replacement}",
                    each.origin, each.condition.0
                )
            }
        })
        .collect();
    Box::leak(targets.join(",").into_boxed_str())
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contract::packages(),
        crate::fixtures::contract::unnamed_requirement(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    cases::run(WIRING_CASES, Word::Succeeds, |set| {
        Ok(selected_wiring(&set))
    });
}

fn repository() -> PackageSet {
    let mut app = named("app/pyproject.toml", "app");
    app.declared.requirements.push(Requirement {
        written: Written("Lib_One==2".into()),
        kind: DependencyKind::Normal,
        optional: Optionality::Required,
        reference: Reference::Named,
        origin: DependencyOrigin::Registry,
        specifier: Specifier("==2".into()),
        exact: Flag::Raised,
        checkout: Checkout::default(),
        interpreter: Interpreter::default(),
    });
    PackageSet {
        packages: vec![
            app,
            named("lib/pyproject.toml", "lib-one"),
            named("vendor/pyproject.toml", "vendor"),
        ],
        refused: vec![],
    }
}

fn files() -> [FilePath; 3] {
    [
        "app/pyproject.toml",
        "lib/pyproject.toml",
        "vendor/pyproject.toml",
    ]
    .map(|path| FilePath::from(path.to_owned()))
}

fn expected(target: &str) -> Dependency {
    Dependency {
        source: ManifestPath("app/pyproject.toml".into()),
        target: Some(ManifestPath(target.into())),
        name: DependencyName::Named {
            binding: PackageName("Lib_One".into()),
            package: Normalized("lib-one".into()),
        },
        origin: DependencyOrigin::Registry,
        kind: DependencyKind::Normal,
        condition: Marker("".into()),
        optional: Optionality::Required,
        requirement: Specifier("==2".into()),
        exact: Flag::Raised,
        checkout: Checkout::default(),
        interpreter: Interpreter::default(),
        replacement: Replacement::default(),
    }
}

fn check(service: &impl DependenciesServicePort) {
    let mut unnamed = repository();
    let requirement = &mut unnamed.packages[0].declared.requirements[0];
    requirement.written = Written("".into());
    requirement.reference = Reference::Unresolvable;
    requirement.origin = DependencyOrigin::Path;
    requirement.specifier = Specifier("".into());
    requirement.exact = Flag::Lowered;
    let term = Terms::unknown_symbol(
        &ryo_provider_fixtures::terms(QuietKit),
        UnknownReason::from(22),
    );
    assert_eq!(
        service.dependencies_of(&unnamed).0,
        vec![Dependency {
            target: None,
            name: DependencyName::Unnamed(term),
            origin: DependencyOrigin::Path,
            requirement: Specifier("".into()),
            exact: Flag::Lowered,
            ..expected("lib/pyproject.toml")
        }]
    );
    assert_eq!(
        service.url_revision(PatternPart("git+ssh://user@host/lib@main#egg=lib")),
        Revision("main".into())
    );
    assert_eq!(
        service.checkout_of(&Written("lib @ git+https://host/lib@v1".into())),
        Checkout {
            revision: Revision("v1".into()),
            ..Checkout::default()
        }
    );
    assert_eq!(
        service.pep440_exactness(&Specifier("==2.*".into())),
        Flag::Lowered
    );
    assert_eq!(
        service.poetry_exactness(&Specifier("2.0".into())),
        Flag::Raised
    );
    let set = repository();
    assert_eq!(
        service.dependencies_of(&set).0,
        vec![expected("lib/pyproject.toml")]
    );
    assert_eq!(
        service.wirings_in(&files(), &set),
        Wired {
            rows: vec![Wiring {
                source: FileId::from(0),
                target: FileId::from(1),
                dependency: expected("lib/pyproject.toml")
            }],
            refused: vec![]
        }
    );
}

/// The vendor directory takes over the distribution name of the normal library.
#[derive(Clone)]
struct Vendored<P>(P);

impl<P: PackagesServicePort> PackagesServicePort for Vendored<P> {
    fn normalized(&self, name: &PackageName) -> Normalized {
        match name.0.as_ref() {
            "lib-one" => Normalized("upstream".into()),
            "vendor" => Normalized("lib-one".into()),
            _ => self.0.normalized(name),
        }
    }
    fn parsed(&self, requirement: &Written) -> Parsed {
        let mut parsed = self.0.parsed(requirement);
        parsed.name = self.normalized(&parsed.written);
        parsed
    }
    fn specifier_of(&self, requirement: &Written) -> Specifier {
        self.0.specifier_of(requirement)
    }
    fn url_origin(&self, url: PatternPart<'_>) -> DependencyOrigin {
        self.0.url_origin(url)
    }
    fn origin_of(&self, requirement: &Written) -> DependencyOrigin {
        self.0.origin_of(requirement)
    }
    fn locating(&self, directory: Directory<'_>, relative: PatternPart<'_>) -> Reference {
        self.0.locating(directory, relative)
    }
    fn file_of(&self, files: &[FilePath], manifest: &ManifestPath) -> ManifestFileMatch {
        self.0.file_of(files, manifest)
    }
    fn causes_of(&self, packages: &PackageSet) -> RefusalCauses {
        self.0.causes_of(packages)
    }
    fn members_of(&self, packages: &PackageSet) -> PackageMemberships<ManifestPath> {
        self.0.members_of(packages)
    }
    fn holdings_in(&self, files: &[FilePath], packages: &PackageSet) -> Wired<WorkspaceMembership> {
        self.0.holdings_in(files, packages)
    }
    fn placed_in(&self, files: &[FilePath], packages: &PackageSet) -> Wired<FilePlacement> {
        self.0.placed_in(files, packages)
    }
}

#[derive(Clone, Debug, Default)]
struct WiringKit(Arc<AtomicUsize>);
impl Instruments for WiringKit {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        assert_eq!(
            point,
            PointName::from(
                "ryo_python::domain::dependencies::service::DependencyReader.wirings_in"
            )
        );
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 0);
        point
    }
    fn leave(&self, start: PointName, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            PointName::from(
                "ryo_python::domain::dependencies::service::DependencyReader.wirings_in"
            )
        );
        assert_eq!(counts.len(), 0);
        assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 1);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// The selected package policy must change the target and balance the injected recorder.
const WIRING_CASES: &[Case<PackageSet, usize, Failure>] = &[Case {
    name: CaseName("selected_package_names_change_the_wired_manifest"),
    word: Word::Succeeds,
    input: repository,
    expect: Expect::Value(2),
}];

fn selected_wiring(set: &PackageSet) -> usize {
    let kit = WiringKit::default();
    let service = super::factory::new(
        Vendored(crate::fixtures::contract::packages()),
        crate::fixtures::contract::unnamed_requirement(),
        kit.clone(),
    );
    assert_eq!(
        service.wirings_in(&files(), set),
        Wired {
            rows: vec![Wiring {
                source: FileId::from(0),
                target: FileId::from(2),
                dependency: expected("vendor/pyproject.toml")
            }],
            refused: vec![]
        }
    );
    kit.0.load(Ordering::SeqCst)
}
