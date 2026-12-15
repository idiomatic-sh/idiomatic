//! Compare actual UTF-8 ranges and slash policy with the original capture cases.
use super::types::{PathFragment, PatternFragment};
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operands::types::CaptureSeparator;
use crate::operator_catalog::types::CaptureArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::PlanInput;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn domain_capture_service_test_succeeds() {
    for (label, pattern, text, expected) in [
        (
            "slots_never_split_utf8_characters",
            "{a}{b}",
            "éab",
            "é,ab|éa,b",
        ),
        (
            "ordinary_slot_does_not_cross_slashes",
            "{a}.rs",
            "a/b.rs",
            "",
        ),
        (
            "crossing_slot_keeps_path_separator",
            "{*a}.rs",
            "a/b.rs",
            "a/b",
        ),
        ("empty_slot_is_not_a_match", "{a}.rs", ".rs", ""),
    ] {
        let mut slots = Vec::new();
        let mut matches = Vec::new();
        super::item::walk(
            PatternFragment(pattern),
            PathFragment("/"),
            PathFragment(text),
            PathFragment(text),
            &mut slots,
            &mut |ranges| {
                matches.push(
                    ranges
                        .iter()
                        .map(|range| {
                            text.get(range.0.clone())
                                .expect("slot on a character boundary")
                        })
                        .collect::<Vec<_>>()
                        .join(","),
                );
            },
        );
        assert_eq!(slots.len(), 0);
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/capture/service_test.rs",
            label,
            &expected,
            &matches.join("|").as_str(),
        );
    }
}

#[test]
fn open_ended_slot_consumes_the_remainder() {
    let mut matches = Vec::new();
    super::item::walk(
        PatternFragment("{a"),
        PathFragment("/"),
        PathFragment("éab"),
        PathFragment("éab"),
        &mut Vec::new(),
        &mut |ranges| matches.extend(ranges.iter().map(|slot| slot.0.clone())),
    );
    assert_eq!(matches.len(), 1);
    assert_eq!(matches.first(), Some(&(0..4)));
}

#[test]
fn capture_resident_dictionary() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let shape: Shape = vec![ShapeColumn {
        name: "path".to_owned().into(),
        kind: CellKind::Symbol,
    }]
    .into();
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let resident = vec![b'r'; 1024 * 1024];
    let seed = fixture_words.reserve(&mut dictionary, resident.as_slice().into());
    let archived = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/run/django/case.toml"
    ))
    .lines()
    .find_map(|line| line.strip_prefix("file = \"")?.strip_suffix('"'))
    .expect("the restored Django receipt records its source path");
    let sources = [archived, "django/β/δ.rs", archived];
    let ids = sources.map(|word| {
        [u64::from(u32::from(
            fixture_words.intern(&mut dictionary, word.as_bytes().into()),
        ))]
    });
    let data = TestTable::from_rows(&shape, &ids.each_ref().map(<[_; 1]>::as_slice));
    let call = OperatorCall::Capture(CaptureArguments {
        from: 0.into(),
        path: "path".to_owned().into(),
        pattern: "django/{*a}/{b}".to_owned().into(),
        captures: vec!["a".to_owned().into(), "b".to_owned().into()],
        separator: CaptureSeparator::Written("/".to_owned().into()),
    });
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![data],
        Off,
        dictionary,
    )
    .unwrap();
    let NodeTable::Materialized(output) = test_worker::execute(&mut work).unwrap() else {
        panic!("three authored rows")
    };
    let words = work.context.symbols();
    for (row, expected) in output.rows_as_words().iter().zip([
        ["db/models", "query.py"],
        ["β", "δ.rs"],
        ["db/models", "query.py"],
    ]) {
        assert_eq!(row.len(), 3);
        for (id, piece) in row[1..].iter().zip(expected) {
            let id = u32::try_from(*id).unwrap().into();
            let actual: &[u8] = TextBytes::from(&words[id]).into();
            assert_eq!(actual, piece.as_bytes());
            assert_eq!(
                fixture_words.find(&*words, piece.as_bytes().into()),
                ryo_symbols::lookup::types::TextLookup::Found(id)
            );
        }
    }
    assert_eq!(output.rows_as_words().len(), 3);
    assert_eq!(
        <&[u8]>::from(TextBytes::from(&words[seed])),
        resident.as_slice()
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Capture, super::factory::new),
        OperatorName::Capture,
        &[0],
        crate::cases::appended(&[("part", CellKind::Symbol)]),
        Recipe::Read,
    );
}
