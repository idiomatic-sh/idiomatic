//! The `package_dependency` item's cases, every row in full.
use super::item::PackageDependencyItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::project;
use crate::fixtures::project::{MONOREPO, Reading, WITH_A_BROKEN_MANIFEST, WORKSPACE};
use ryo_language::Relation;

/// The manifests and files of a repository: each file with its path and its text.
type Input = &'static [(&'static str, &'static str)];
/// What the item writes for it: every row, every column shown, and why it reads the relation only in part.
type Value = Reading;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("readers_share_distribution_names_and_keep_format_specific_pin_rules"),
        word: Word::Succeeds,
        input: || {
            &[
                (
                    "a/pyproject.toml",
                    "[project]\nname = 'a'\ndependencies = ['Demo_Lib==2']\n",
                ),
                (
                    "b/pyproject.toml",
                    "[tool.poetry.dependencies]\nDemo_Lib = '2'\n",
                ),
                ("c/Pipfile", "[packages]\nDemo_Lib = '>=2'\n"),
                ("d/requirements.txt", "Demo_Lib==2\n"),
            ]
        },
        expect: Expect::Value(Reading {
            rows: &[
                r#"a/pyproject.toml >  "Demo_Lib" "demo-lib" Normal "" Required Registry <"==2">!"#,
                r#"b/pyproject.toml >  "Demo_Lib" "demo-lib" Normal "" Required Registry <"2">!"#,
                r#"c/Pipfile >  "Demo_Lib" "demo-lib" Normal "" Required Registry <">=2">"#,
                r#"d/requirements.txt >  "Demo_Lib" "demo-lib" Normal "" Required Registry <"==2">!"#,
            ],
            causes: &[],
        }),
    },
    Case {
        name: CaseName("a_direct_path_keeps_the_unknown_term_distinct_from_empty_text"),
        word: Word::Succeeds,
        input: || &[("requirements.txt", "./vendor/lib\nrequests==2\n")],
        expect: Expect::Value(Reading {
            rows: &[
                r#"requirements.txt >  <unnamed> <unnamed> Normal "" Required Path"#,
                r#"requirements.txt >  "requests" "requests" Normal "" Required Registry <"==2">!"#,
            ],
            causes: &[],
        }),
    },
    Case {
        name: CaseName("a_workspace_and_its_packages"),
        word: Word::Succeeds,
        input: || WORKSPACE,
        expect: Expect::Value(Reading {
            rows: &[
                "packages/lib.two/pyproject.toml > packages/lib_one/pyproject.toml \"lib-one\" \"lib-one\" Normal \"sys_platform == 'win32'\" Required Registry",
                "packages/lib_one/pyproject.toml >  \"numpy\" \"numpy\" Normal \"\" Required Registry <\"==2.1.0\">!",
                "pyproject.toml > packages/lib_one/pyproject.toml \"Lib-One\" \"lib-one\" Normal \"\" Required Registry <\">=1.0\">",
                "pyproject.toml >  \"requests\" \"requests\" Normal \"python_version >= '3.9'\" Required Registry <\">=2\">",
                "pyproject.toml > packages/lib.two/pyproject.toml \"lib.two\" \"lib-two\" Normal \"\" Optional Registry",
                "pyproject.toml >  \"pytest\" \"pytest\" Dev \"\" Required Registry",
                "pyproject.toml > packages/lib_one/pyproject.toml \"lib-one\" \"lib-one\" Dev \"\" Required Registry",
                "pyproject.toml >  \"setuptools\" \"setuptools\" Build \"\" Required Registry <\">=61\">",
            ],
            causes: &[],
        }),
    },
    Case {
        name: CaseName("a_monorepo_merges_pyproject_a_uv_workspace_and_requirements_dev"),
        word: Word::Succeeds,
        input: || MONOREPO,
        expect: Expect::Value(Reading {
            rows: &[
                "pyproject.toml > packages/lib_one/pyproject.toml \"lib-one\" \"lib-one\" Normal \"\" Required Registry <\">=1\">",
                "pyproject.toml >  \"pytest\" \"pytest\" Dev \"\" Required Registry",
                "pyproject.toml > packages/lib_one/pyproject.toml \"lib-one\" \"lib-one\" Dev \"sys_platform == 'win32'\" Required Registry",
            ],
            causes: &[],
        }),
    },
    Case {
        name: CaseName("a_manifest_the_tool_cannot_read_leaves_the_relation_read_in_part"),
        word: Word::Succeeds,
        input: || WITH_A_BROKEN_MANIFEST,
        expect: Expect::Value(Reading {
            rows: &[],
            causes: &["b/pyproject.toml: unclosed table, expected `]`"],
        }),
    },
];

fn subject(files: Input) -> Value {
    project::reading::<PackageDependencyItem, _>(&crate::fixtures::manifest::worker(), files)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &crate::fixtures::manifest::worker(),
        &PackageDependencyItem,
        Relation::PackageDependency,
        CASES,
    );
}
