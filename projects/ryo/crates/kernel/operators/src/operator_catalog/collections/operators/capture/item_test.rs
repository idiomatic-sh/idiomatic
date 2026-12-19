//! Verify capture dispatch and the lifetime of the file dictionary.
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
fn capture_resident_dictionary() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
        operator_sample!(Capture, super::factory::new),
        OperatorName::Capture,
        &[0],
        crate::cases::appended(&[("part", CellKind::Symbol)]),
        Recipe::Read,
    );
}
