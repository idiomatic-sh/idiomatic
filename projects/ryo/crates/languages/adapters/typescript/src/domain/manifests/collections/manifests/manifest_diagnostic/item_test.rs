//! The `manifest_diagnostic` item's cases: a manifest the reader refuses, and a `catalog:` requirement no catalog answers, are rows; a
//! repository read whole gives none.
use super::item::ManifestDiagnosticItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::manifest as projects;
use crate::fixtures::manifest::{WORKSPACE, shown};
use ryo_language::Relation;

type Files = &'static [(&'static str, &'static str)];

/// A nested manifest that is not JSON and a package; the request lists its files by path, so the nested manifest is file 0.
const NOT_JSON: Files = &[
    ("lib/package.json", "{"),
    ("package.json", r#"{"name":"root"}"#),
];

/// A requirement on a catalog the repository does not write.
const NO_CATALOG: Files = &[(
    "package.json",
    r#"{"name":"root","dependencies":{"left":"catalog:"}}"#,
)];

type Input = Files;
/// The rows written, one line for each, every column shown.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("manifests_the_reader_reads_say_nothing"),
        word: Word::Succeeds,
        input: || WORKSPACE,
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("a_manifest_that_is_not_json_is_a_row_of_the_parse_at_the_file_origin"),
        word: Word::Succeeds,
        input: || NOT_JSON,
        expect: Expect::Value(
            "0 0..0 file-origin parse package.json unreadable-manifest EOF while parsing an object at line 1 column 1",
        ),
    },
    Case {
        name: CaseName("a_catalog_requirement_no_catalog_answers_is_a_row_of_the_validation"),
        word: Word::Succeeds,
        input: || NO_CATALOG,
        expect: Expect::Value(
            "0 0..0 file-origin validation package.json unresolved-catalog-entry no catalog `default` has an entry for `left`: its version is unknown",
        ),
    },
];

fn subject(files: Input) -> Value {
    let (written, symbols) =
        projects::read::<ManifestDiagnosticItem, _>(&crate::fixtures::manifest::worker(), files);
    let lines: Vec<String> = written
        .rows
        .iter()
        .map(|row| {
            format!(
                "{} {}..{} {} {} {} {} {}",
                u32::from(row.file),
                u32::from(row.span.start),
                u32::from(row.span.end),
                shown(&symbols, row.location_kind),
                shown(&symbols, row.phase),
                shown(&symbols, row.schema),
                shown(&symbols, row.code),
                shown(&symbols, row.message)
            )
        })
        .collect();
    // The answer is leaked: a case compares it with text that lives for the whole run.
    Box::leak(lines.join("\n").into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &crate::fixtures::manifest::worker(),
        &ManifestDiagnosticItem,
        Relation::ManifestDiagnostic,
        &[],
        &[
            "1 0..0 file-origin parse package.json unreadable-manifest EOF while parsing an object at line 1 column 1",
        ],
        &[],
    );
}
