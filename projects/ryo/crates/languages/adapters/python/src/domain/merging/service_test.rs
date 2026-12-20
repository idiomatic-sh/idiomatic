//! The `merging` service's cases: the manifests of one directory are one package.
use super::interface::MergingServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{
    Checkout, Declared, Interpreter, ManifestPath, Naming, Package, PackageName, Reference,
    Requirement, Specifier, Written,
};
use crate::fixtures::contract::QuietKit;
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::Flag;
use ryo_language::Optionality;

/// The manifests of a repository: each with its path, the name it declares if it declares one, and its requirements.
type Input = &'static [(&'static str, &'static str, &'static [&'static str])];
/// The packages: each with its manifest, its name and its requirements, as one line.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("manifests_of_one_directory_are_one_package_named_by_the_one_that_names_it"),
        word: Word::Succeeds,
        input: || {
            &[
                ("requirements.txt", "", &["b", "a"]),
                ("pyproject.toml", "app", &["a"]),
            ]
        },
        expect: Expect::Value("pyproject.toml app a,b"),
    },
    Case {
        name: CaseName("manifests_of_two_directories_are_two_packages"),
        word: Word::Succeeds,
        input: || {
            &[
                ("a/pyproject.toml", "a", &[]),
                ("b/pyproject.toml", "b", &[]),
            ]
        },
        expect: Expect::Value("a/pyproject.toml a ; b/pyproject.toml b"),
    },
    Case {
        name: CaseName("a_directory_that_names_nothing_and_needs_nothing_is_no_package"),
        word: Word::Succeeds,
        input: || &[("pyproject.toml", "", &[])],
        expect: Expect::Value(""),
    },
];

fn packages(manifests: Input) -> Vec<Package> {
    manifests
        .iter()
        .map(|(path, name, requirements)| Package {
            manifest: ManifestPath((*path).into()),
            declared: Declared {
                name: if name.is_empty() {
                    Naming::Unnamed
                } else {
                    Naming::Named(PackageName((*name).into()))
                },
                members: Vec::new(),
                excludes: Vec::new(),
                requirements: requirements
                    .iter()
                    .map(|each| Requirement {
                        written: Written((*each).into()),
                        kind: DependencyKind::Normal,
                        optional: Optionality::Required,
                        reference: Reference::Named,
                        origin: DependencyOrigin::Registry,
                        specifier: Specifier(Box::default()),
                        exact: Flag::Lowered,
                        checkout: Checkout::default(),
                        interpreter: Interpreter::default(),
                    })
                    .collect(),
                sources: Vec::new(),
                overrides: Vec::new(),
            },
        })
        .collect()
}

fn subject(manifests: Input) -> Value {
    let found = crate::domain::packages::types::PackageList(packages(manifests));
    let lines: Vec<String> = super::factory::new(QuietKit)
        .merged(found)
        .iter()
        .map(|package| {
            let name = match &package.declared.name {
                Naming::Named(name) => name.0.to_string(),
                Naming::Unnamed => String::new(),
            };
            let needs: Vec<&str> = package
                .declared
                .requirements
                .iter()
                .map(|each| &*each.written.0)
                .collect();
            let line = format!("{} {name} {}", package.manifest.0, needs.join(","));
            line.trim_end().to_owned()
        })
        .collect();
    Box::leak(lines.join(" ; ").into_boxed_str())
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A named declaration takes precedence even when its path sorts after an anonymous one.
fn check(service: &impl MergingServicePort) {
    let inputs = packages(&[
        ("z/pyproject.toml", "other", &["c"]),
        ("a/Pipfile", "", &["a", "b"]),
        ("a/pyproject.toml", "app", &["b"]),
        ("empty/pyproject.toml", "", &[]),
    ]);
    let expected = packages(&[
        ("a/pyproject.toml", "app", &["b", "a"]),
        ("z/pyproject.toml", "other", &["c"]),
    ]);
    assert_eq!(
        service
            .merged(crate::domain::packages::types::PackageList(inputs))
            .0,
        expected
    );
}
