//! The `packages` service's cases: names and requirements.
use super::interface::PackagesServicePort;
use super::types::{
    Cause, Declared, FilePlacement, ManifestPath, Marker, Naming, Normalized, Package,
    PackageLocation, PackageName, PackageSet, Parsed, PythonManifestRefusal, Reason, Reference,
    Specifier, Wired, WorkspaceMembership, Written,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::dependencies::interface::DependenciesServicePort as _;
use crate::domain::patterns::types::{Directory, PackageMembership, Pattern, PatternPart};
use crate::fixtures::contract::QuietKit;
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::author::types::FilePath;

/// What a row asks: which of the service's questions, and its text.
type Input = (Question, &'static str);
/// The answer, as text.
type Value = &'static str;
type Failure = ();

/// The questions the service answers.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The name, normalized.
    Normalized,
    /// The requirement: its name, as written, normalized, and its marker.
    Parsed,
    /// The version a PEP 508 requirement asks for, and whether it admits one version only.
    Pep440,
    /// The same of a Poetry constraint.
    Poetry,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_name_is_lower_case_with_each_run_of_separators_one_dash"),
        word: Word::Succeeds,
        input: || (Question::Normalized, "Friendly__Bard.-Two"),
        expect: Expect::Value("friendly-bard-two"),
    },
    Case {
        name: CaseName("a_requirement_is_read_for_its_name_and_its_marker"),
        word: Word::Succeeds,
        input: || {
            (
                Question::Parsed,
                "Requests[security] (>=2.8.1) ; python_version >= '3.9'",
            )
        },
        expect: Expect::Value("Requests | requests | python_version >= '3.9'"),
    },
    Case {
        name: CaseName("a_requirement_with_a_version_and_no_marker_has_none"),
        word: Word::Succeeds,
        input: || (Question::Parsed, "lib.two>=1.0,<2"),
        expect: Expect::Value("lib.two | lib-two | "),
    },
    Case {
        name: CaseName("a_pin_is_its_version_and_exact"),
        word: Word::Succeeds,
        input: || (Question::Pep440, "fastapi==0.115.0"),
        expect: Expect::Value("==0.115.0 | exact"),
    },
    Case {
        name: CaseName(
            "extras_parentheses_and_a_marker_are_not_the_version_and_a_pin_in_a_conjunction_is_exact",
        ),
        word: Word::Succeeds,
        input: || {
            (
                Question::Pep440,
                "Lib_One[fast] (>=1, ==1.4.2) ; python_version < '3.12'",
            )
        },
        expect: Expect::Value(">=1, ==1.4.2 | exact"),
    },
    Case {
        name: CaseName("a_wildcard_pin_is_a_family"),
        word: Word::Succeeds,
        input: || (Question::Pep440, "requests==2.*"),
        expect: Expect::Value("==2.* | a range"),
    },
    Case {
        name: CaseName("arbitrary_equality_is_exact"),
        word: Word::Succeeds,
        input: || (Question::Pep440, "legacy===1.0-custom"),
        expect: Expect::Value("===1.0-custom | exact"),
    },
    Case {
        name: CaseName("a_name_alone_asks_for_no_version"),
        word: Word::Succeeds,
        input: || (Question::Pep440, "httpx"),
        expect: Expect::Value(" | a range"),
    },
    Case {
        name: CaseName("a_direct_reference_asks_for_no_version"),
        word: Word::Succeeds,
        input: || (Question::Pep440, "pkg @ https://example.com/pkg.whl"),
        expect: Expect::Value(" | a range"),
    },
    Case {
        name: CaseName("a_poetry_bare_version_is_exact"),
        word: Word::Succeeds,
        input: || (Question::Poetry, "1.2.3"),
        expect: Expect::Value("1.2.3 | exact"),
    },
    Case {
        name: CaseName("a_poetry_caret_is_a_range"),
        word: Word::Succeeds,
        input: || (Question::Poetry, "^1.2"),
        expect: Expect::Value("^1.2 | a range"),
    },
    Case {
        name: CaseName("poetry_alternatives_are_a_range"),
        word: Word::Succeeds,
        input: || (Question::Poetry, "1.2.3 || 2.0.0"),
        expect: Expect::Value("1.2.3 || 2.0.0 | a range"),
    },
];

fn subject((question, first): Input) -> Value {
    let packages = crate::fixtures::contract::packages();
    let text = match question {
        Question::Normalized => packages
            .normalized(&PackageName(first.into()))
            .0
            .into_string(),
        Question::Parsed => {
            let read = packages.parsed(&Written(first.into()));
            format!("{} | {} | {}", read.written.0, read.name.0, read.marker.0)
        }
        Question::Pep440 => {
            let specifier = packages.specifier_of(&Written(first.into()));
            let exact = crate::fixtures::contract::dependencies().pep440_exactness(&specifier);
            shown_version(&specifier, exact)
        }
        Question::Poetry => {
            let specifier = Specifier(first.into());
            let exact = crate::fixtures::contract::dependencies().poetry_exactness(&specifier);
            shown_version(&specifier, exact)
        }
    };
    Box::leak(text.into_boxed_str())
}

/// A version and whether it is exact, as a row states them.
fn shown_version(specifier: &Specifier, exact: Flag) -> String {
    let admits = if exact == Flag::Raised {
        "exact"
    } else {
        "a range"
    };
    format!("{} | {admits}", specifier.0)
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::domain::patterns::factory::new(QuietKit),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl PackagesServicePort) {
    let text = Written("Foo_Bar[fast] (==2) ; os_name == 'nt'".into());
    assert_eq!(
        service.normalized(&PackageName("Foo_Bar".into())),
        Normalized("foo-bar".into())
    );
    assert_eq!(
        service.parsed(&text),
        Parsed {
            written: PackageName("Foo_Bar".into()),
            name: Normalized("foo-bar".into()),
            marker: Marker("os_name == 'nt'".into())
        }
    );
    assert_eq!(service.specifier_of(&text), Specifier("==2".into()));
    assert_eq!(
        service.url_origin(PatternPart("file:../pkg")),
        DependencyOrigin::Path
    );
    assert_eq!(
        service.origin_of(&Written("pkg @ git+https://repo".into())),
        DependencyOrigin::Git
    );
    assert_eq!(
        service.locating(Directory("src"), PatternPart("../lib")),
        Reference::Located(PackageLocation("lib".into()))
    );
    assert_eq!(
        service.locating(Directory("src"), PatternPart("../../lib")),
        Reference::Unresolvable
    );
    let files = ["lib/main.py", "lib/pyproject.toml", "pyproject.toml"]
        .map(|path| FilePath::from(path.to_owned()));
    let root = ManifestPath("pyproject.toml".into());
    let member = ManifestPath("lib/pyproject.toml".into());
    let set = workspace(root.clone(), member.clone());
    let refused = vec![Cause("bad/Pipfile: invalid".into())];
    assert_eq!(
        service.file_of(&files, &member),
        super::types::ManifestFileMatch::Matched(FileId::from(1))
    );
    assert_eq!(
        service.file_of(&files, &ManifestPath("missing".into())),
        super::types::ManifestFileMatch::Unlisted
    );
    assert_eq!(service.causes_of(&set).0, refused);
    assert_eq!(
        service.members_of(&set).0,
        vec![PackageMembership {
            workspace: root,
            package: member
        }]
    );
    assert_eq!(
        service.holdings_in(&files, &set),
        Wired {
            rows: vec![WorkspaceMembership {
                workspace: FileId::from(2),
                package: FileId::from(1)
            }],
            refused: refused.clone()
        }
    );
    assert_eq!(
        service.placed_in(&files, &set),
        Wired {
            rows: vec![
                FilePlacement {
                    path: FileId::from(0),
                    package: FileId::from(1)
                },
                FilePlacement {
                    path: FileId::from(1),
                    package: FileId::from(1)
                },
                FilePlacement {
                    path: FileId::from(2),
                    package: FileId::from(2)
                },
            ],
            refused
        }
    );
}

fn workspace(root: ManifestPath, member: ManifestPath) -> PackageSet {
    let declared = Declared {
        name: Naming::Unnamed,
        members: vec![],
        excludes: vec![],
        requirements: vec![],
        sources: vec![],
        overrides: vec![],
    };
    PackageSet {
        packages: vec![
            Package {
                manifest: root,
                declared: Declared {
                    members: vec![Pattern("lib".into())],
                    ..declared.clone()
                },
            },
            Package {
                manifest: member,
                declared,
            },
        ],
        refused: vec![PythonManifestRefusal {
            manifest: ManifestPath("bad/Pipfile".into()),
            reason: Reason("invalid".into()),
        }],
    }
}
