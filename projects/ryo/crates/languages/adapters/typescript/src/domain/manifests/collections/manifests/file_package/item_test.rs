//! Nearest package ownership includes manifests and nonmember packages.
use super::item::FilePackageItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::manifest as projects;
use crate::fixtures::manifest::WORKSPACE;
use crate::fixtures::project::{UNNAMED_NESTED, UNNAMED_ROOT};
use ryo_language::Relation;

type Files = &'static [(&'static str, &'static str)];
type Input = (Files, &'static [(u32, u32)]);
type Value = bool;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("each_file_uses_its_nearest_package"),
        word: Word::Succeeds,
        input: || {
            (
                WORKSPACE,
                &[
                    (0, 1),
                    (1, 1),
                    (2, 3),
                    (3, 3),
                    (4, 3),
                    (5, 5),
                    (6, 6),
                    (7, 6),
                ],
            )
        },
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("unnamed_root_owns_its_files"),
        word: Word::Succeeds,
        input: || (UNNAMED_ROOT, &[(0, 1), (1, 1), (2, 3), (3, 3)]),
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("unnamed_nested_package_owns_its_directory"),
        word: Word::Succeeds,
        input: || (UNNAMED_NESTED, &[(0, 1), (1, 1), (2, 2), (3, 3)]),
        expect: Expect::Value(true),
    },
];
fn subject((files, expected): Input) -> Value {
    let (written, _) =
        projects::read::<FilePackageItem, _>(&crate::fixtures::manifest::worker(), files);
    written.partial == 0
        && written
            .rows
            .iter()
            .map(|row| (u32::from(row.path), u32::from(row.package)))
            .collect::<Vec<_>>()
            == expected
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &crate::fixtures::manifest::worker(),
        &FilePackageItem,
        Relation::FilePackage,
        &["0 in 3", "1 in 2", "2 in 2", "3 in 3"],
        &[],
        &[(None, "EOF while parsing an object at line 1 column 1")],
    );
}
