//! Prefixes use every separator position, including overlapping matches in arbitrary source bytes.
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::PrefixesArguments;
use crate::prepare::types::PlanInput;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn prefixes_preserve_overlapping_separators_and_binary_spellings() -> Result<(), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "text".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "origin".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let mut words = fixture_words.layer(&FrozenDictionary::default());
    let encoded = [b"aaa".as_slice(), b"\xffaa\x80".as_slice(), b"".as_slice()]
        .map(|text| u64::from(u32::from(fixture_words.intern(&mut words, text.into()))));
    let rows = TestTable::from_rows(
        &shape,
        &[
            &[encoded[0], 1],
            &[u64::MAX, 2],
            &[encoded[1], 3],
            &[encoded[2], 4],
            &[encoded[0], 5],
        ],
    );
    let args = |sep: &str| {
        OperatorCall::Prefixes(PrefixesArguments {
            from: 0.into(),
            text: "text".to_owned().into(),
            separator: sep.to_owned().into(),
            output: "prefix".to_owned().into(),
        })
    };
    let mut job = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&args("aa"), &[PlanInput::Supplied(0.into())])],
        std::slice::from_ref(&shape),
        vec![rows.clone()],
        Off,
        words,
    )?;
    let NodeTable::Materialized(result) = test_worker::execute(&mut job)? else {
        return Err(OperatorFault::NotRun);
    };
    let rows_seen = result
        .rows_as_words()
        .into_iter()
        .map(|row| {
            let [text, payload, prefix] = row.as_slice() else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let id = u32::try_from(*prefix).map_err(|_overflow| OperatorFault::Unbound)?;
            let spelling =
                <&[u8]>::from(TextBytes::from(&job.context.symbols()[id.into()])).to_vec();
            Ok((*text, *payload, spelling))
        })
        .collect::<Result<Vec<_>, OperatorFault>>()?;
    let expected = [
        (0, 1, b"".as_slice()),
        (0, 1, b"a"),
        (0, 1, b"aaa"),
        (1, 3, b"\xff"),
        (1, 3, b"\xffaa\x80"),
        (2, 4, b""),
        (0, 5, b""),
        (0, 5, b"a"),
        (0, 5, b"aaa"),
    ];
    assert_eq!(
        rows_seen,
        expected.map(|(source, payload, bytes)| (encoded[source], payload, bytes.to_vec()))
    );
    let mut bad = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &args(""),
        [PlanInput::Supplied(0.into())],
        &[shape],
        vec![rows],
        Off,
    )?;
    assert!(matches!(
        test_worker::execute(&mut bad),
        Err(OperatorFault::WrongBinding)
    ));
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Prefixes, super::factory::new),
        OperatorName::Prefixes,
        &[0],
        crate::cases::appended(&[("output", CellKind::Symbol)]),
        Recipe::Read,
    );
}
