//! Restore the original word and path spellings through a prepared worker and its own dictionary.
#![cfg(test)]
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operands::types::CaptureSeparator;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::CaptureArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::WordsArguments;
use crate::prepare::types::PlanInput;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const TEXT: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/text/test.rs";

fn words() -> OperatorCall {
    OperatorCall::Words(WordsArguments {
        from: 0.into(),
        text: "text".to_owned().into(),
        word: "word".to_owned().into(),
    })
}

fn captures(pattern: &str, columns: &[&str]) -> OperatorCall {
    OperatorCall::Capture(CaptureArguments {
        from: 0.into(),
        path: "text".to_owned().into(),
        pattern: pattern.to_owned().into(),
        captures: columns
            .iter()
            .map(|column| (*column).to_owned().into())
            .collect(),
        separator: CaptureSeparator::Written("/".to_owned().into()),
    })
}

/// Resolve emitted word IDs back through the real worker dictionary, keeping original columns as well.
fn output(
    call: &OperatorCall,
    texts: &[&str],
    provided: bool,
) -> Result<Vec<Vec<String>>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut symbols = fixture_words.layer(&FrozenDictionary::default());
    let ids = texts
        .iter()
        .map(|text| {
            [u64::from(u32::from(
                fixture_words.intern(&mut symbols, text.as_bytes().into()),
            ))]
        })
        .collect::<Vec<_>>();
    let rows = ids.iter().map(<[_; 1]>::as_slice).collect::<Vec<_>>();
    let tables = if provided {
        vec![TestTable::from_rows(&shape, &rows)]
    } else {
        Vec::new()
    };
    let mut worker = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(call, &[PlanInput::Relation(0.into())])],
        &[shape],
        tables,
        Off,
        symbols,
    )?;
    let result = match test_worker::execute(&mut worker)? {
        NodeTable::Empty => Vec::new(),
        NodeTable::Materialized(output) => output.rows_as_words(),
        NodeTable::Absent => return Err(OperatorFault::NotRun),
    };
    let output_symbols = worker.context.symbols();
    Ok(result
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|id| {
                    let bytes: &[u8] = TextBytes::from(
                        &output_symbols[u32::try_from(id).expect("native word ID").into()],
                    )
                    .into();
                    std::str::from_utf8(bytes)
                        .expect("authored UTF-8 word")
                        .to_owned()
                })
                .collect()
        })
        .collect())
}

/// Original input and independently expected spellings, separated by a tab.
fn split_case(label: &str) -> (&'static str, &'static str) {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/run/word-splits.capture"
    ))
    .lines()
    .find_map(|line| {
        let (name, row) = line.split_once('\t')?;
        if name != label {
            return None;
        }
        let (input, expected) = row.split_once('\t')?;
        Some((input, expected.strip_prefix('"')?.strip_suffix('"')?))
    })
    .expect("named original word-split fixture")
}

#[test]
fn domain_words_service_test_succeeds() {
    for label in [
        "case_digit_and_acronym_boundaries",
        "punctuation_and_unicode_lowercase",
        "separators_never_emit_empty_words",
    ] {
        let (input, expected) = split_case(label);
        let actual = output(&words(), &[input], true)
            .unwrap()
            .into_iter()
            .map(|row| {
                assert_eq!(row.first().map(String::as_str), Some(input));
                row[1].clone()
            })
            .collect::<Vec<_>>()
            .join("|");
        for source in [
            "crates/ryo/crates/operators/src/domain/words/service_test.rs",
            "crates/ryo/crates/values/src/domain/words/service_test.rs",
        ] {
            crate::cases::check(source, label, &expected, &actual.as_str());
        }
    }
}

#[test]
fn text_succeeds() {
    let (phrase, spellings) = split_case("a_text_splits_where_a_word_ends");
    let split = spellings
        .split('|')
        .map(|word| vec![phrase, word])
        .collect::<Vec<_>>();
    for (label, call, inputs, expected) in [
        (
            "a_text_splits_where_a_word_ends",
            words(),
            vec![phrase],
            split,
        ),
        (
            "a_text_without_letters_has_no_words",
            words(),
            vec![" -- ... "],
            vec![],
        ),
        (
            "only_matching_paths_remain",
            captures("src/{module}.rs", &["module"]),
            vec!["src/lib.rs", "src/deep/mod.rs", "README.md"],
            vec![vec!["src/lib.rs", "lib"]],
        ),
        (
            "a_starred_slot_takes_directories",
            captures(
                "{*above}/languages/{name}/{*below}",
                &["above", "name", "below"],
            ),
            vec!["a/b/languages/py/src/x.rs", "languages/py/x.r", ""],
            vec![vec!["a/b/languages/py/src/x.rs", "a/b", "py", "src/x.rs"]],
        ),
        (
            "every_way_a_pattern_matches_is_a_row",
            captures("{*ancestor}/{*rest}", &["ancestor", "rest"]),
            vec!["x/y/z.rs"],
            vec![
                vec!["x/y/z.rs", "x", "y/z.rs"],
                vec!["x/y/z.rs", "x/y", "z.rs"],
            ],
        ),
    ] {
        let expected = expected
            .iter()
            .map(|row| {
                row.iter()
                    .map(|text| (*text).to_owned())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        crate::cases::check(
            TEXT,
            label,
            &expected,
            &output(&call, &inputs, true).unwrap(),
        );
    }
}

#[test]
fn refuses() {
    for (label, call) in [
        ("words_require_their_real_provider", words()),
        (
            "capture_requires_its_real_provider",
            captures("{*ancestor}/{*rest}", &["ancestor", "rest"]),
        ),
    ] {
        crate::cases::check(
            TEXT,
            label,
            &OperatorFault::NotRun,
            &output(&call, &[], false).unwrap_err(),
        );
    }
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Words, super::factory::new),
        OperatorName::Words,
        &[0],
        crate::cases::appended(&[("word", CellKind::Symbol)]),
        Recipe::Read,
    );
}
