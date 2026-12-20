//! Preserve input cells when a constant suffix is written to the worker's prefix writer.
use crate::cases::Recipe;
use crate::kernels::concepts::extend_kernel::interface::ExtendKernelServicePort as _;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::kernels::schema::GraphScratch;
use crate::prepare::types::PreparedNode;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::interface::RunServicePort;
use crate::run::types::NodeTable;
use crate::test_tables::Store;
use crate::test_tables::{TestTable, TestWriter};
use crate::test_worker::{Context, Work};
use crate::{
    compare::types::PlanConstant, compare::types::PlanNumber, operands::types::ExtendedValue,
    operator_catalog::errors::OperatorFault, operator_catalog::types::ExtendArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    prepare::types::PlanInput, test_dispatch,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;

#[test]
fn domain_append_service_test_succeeds() {
    let call = OperatorCall::Extend(ExtendArguments {
        from: 0.into(),
        values: vec![ExtendedValue {
            name: "tail".to_owned().into(),
            value: PlanConstant::Number(PlanNumber::Whole(5.into())),
        }],
    });
    let actual = test_dispatch::hosted_rowset(&call, &[(2, &[&[2, 2]])]).unwrap();
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/append/service_test.rs",
        "append_preserves_duplicate_row_values_and_suffix_order",
        &vec![vec![2, 2, 5]],
        &actual,
    );
}

#[test]
fn physical_extend() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/extend/item_test.rs";

    crate::cases::check(
        source,
        "an_extension_runs_it",
        &true,
        &test_dispatch::extend_entered("operators.kernel.extend")?,
    );
    crate::cases::check(
        source,
        "a_projection_does_not_run_it",
        &false,
        &test_dispatch::project_entered("operators.kernel.extend")?,
    );
    Ok(())
}

const ARCHIVE: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/extend/test.rs";
fn appending(
    cells: &[&[u64]],
    left: PlanConstant,
    right: PlanConstant,
) -> Result<
    Work<
        impl TreeReadServicePort + use<>,
        impl InternServicePort + use<>,
        impl RunServicePort<Store> + use<>,
    >,
    OperatorFault,
> {
    let schema = test_dispatch::numeric_shape(1);
    let source = TestTable::from_rows(&schema, cells);
    let mut work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &crate::test_streams::extend(vec![("literal", left), ("bound", right)]),
        [PlanInput::Hosted(0.into())],
        &[schema],
        vec![],
        Off,
    )?;
    work.input.hosted = vec![source];
    Ok(work)
}
#[test]
fn extend_succeeds() -> Result<(), OperatorFault> {
    let mut nums = appending(
        &[&[1]],
        crate::test_streams::number(1),
        crate::test_streams::number(7),
    )?;
    let schema = |work: &Work<_, _, _>| {
        PreparedNode::from((&work.plan, work.node))
            .shape
            .as_ref()
            .iter()
            .map(|field| field.kind)
            .collect::<Vec<_>>()
    };
    crate::cases::check(
        ARCHIVE,
        "appends_columns",
        &(vec![CellKind::Number; 3], vec![vec![1, 1, 7]]),
        &(schema(&nums), crate::test_streams::output(&mut nums, 0)?),
    );
    let here = PlanConstant::Text("here".to_owned().into());
    let mut words = appending(&[&[1], &[2]], here.clone(), here)?;
    let rows = crate::test_streams::output(&mut words, 0)?;
    let stored = rows
        .iter()
        .map(|row| {
            let [n, left, right] = row.as_slice() else {
                panic!("three original values")
            };
            (
                *n,
                *left == *right,
                crate::test_streams::text(&mut words, *left),
            )
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        ARCHIVE,
        "a_text_is_appended_as_a_name",
        &(
            vec![CellKind::Number, CellKind::Symbol, CellKind::Symbol],
            vec![(1, true, b"here".to_vec()), (2, true, b"here".to_vec())],
        ),
        &(schema(&words), stored),
    );
    Ok(())
}
#[test]
fn extend_refuses() {
    let result = appending(
        &[&[1]],
        crate::test_streams::number(1),
        PlanConstant::Absent,
    )
    .and_then(|mut work| crate::test_streams::output(&mut work, 0));
    crate::cases::check(
        ARCHIVE,
        "an_unbound_extend_parameter_is_refused",
        &Err(OperatorFault::WrongBinding),
        &result,
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Extend, super::factory::new),
        OperatorName::Extend,
        &[0],
        crate::cases::appended(&[("extra", CellKind::Symbol)]),
        Recipe::Read,
    );
}

#[test]
fn extended_text_uses_the_installed_dictionary_service_and_the_current_file() {
    let recorder = Recorder::default();
    let dictionaries = crate::kernel_fixture::symbols(recorder.clone());
    let symbols = dictionaries.layer(&FrozenDictionary::default());
    let worker = crate::kernels::concepts::unary_binding::service_test::worker(dictionaries, Off);
    let arguments = ExtendArguments {
        from: 0.into(),
        values: vec![ExtendedValue {
            name: "suffix".to_owned().into(),
            value: PlanConstant::Text("here".to_owned().into()),
        }],
    };
    let shape = vec![ShapeColumn {
        name: "suffix".to_owned().into(),
        kind: CellKind::Symbol,
    }]
    .into();
    let mut writer = TestWriter::new(&shape);
    let mut file = Context {
        dictionaries: crate::kernel_fixture::symbols(Off),
        dictionary: symbols,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let source = TestTable::from_rows(&shape, &[&[0], &[0]]);
    crate::kernels::concepts::unary::factory::new(
        &worker,
        &source.reader(),
        &mut file,
        &mut writer,
        UnaryScratch {
            graph: &mut GraphScratch::default(),
            projected: &mut DistinctRows::default(),
            numbers: &mut RowBuffer::default(),
        },
    )
    .extend(&arguments)
    .expect("extension");
    let rows = writer.finish().rows_as_words();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], rows[1]);
    let id = u32::try_from(rows[0][0]).expect("symbol");
    let bytes = TextBytes::from(&file.dictionary[id.into()]);
    assert_eq!(<&[u8]>::from(bytes), b"here");
    let snapshot = recorder.snapshot().unwrap();
    let measured = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(measured["symbols.intern"].calls, 1);
}

#[test]
fn the_selected_worker_interns_the_extension_once_in_the_active_file() {
    let recorder = Recorder::default();
    let words = crate::kernel_fixture::symbols(recorder.clone());
    let shape = test_dispatch::numeric_shape(1);
    let source = TestTable::from_rows(&shape, &[&[7], &[9]]);
    let mut work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        words,
        &crate::test_streams::extend(vec![(
            "suffix",
            PlanConstant::Text("here".to_owned().into()),
        )]),
        [PlanInput::Hosted(0.into())],
        &[shape],
        vec![],
        Off,
    )
    .expect("the extension binds against the selected vocabulary");
    work.input.hosted = vec![source];
    let NodeTable::Materialized(table) = crate::test_worker::execute(&mut work).unwrap() else {
        panic!("two original rows must survive the extension");
    };
    let rows = table.rows_as_words();
    let id = u32::try_from(rows[0][1]).unwrap();
    assert_eq!(rows, [[7, u64::from(id)], [9, u64::from(id)]]);
    let bytes = TextBytes::from(&work.context.dictionary[id.into()]);
    assert_eq!(<&[u8]>::from(bytes), b"here");
    let snapshot = recorder.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["symbols.intern"].calls, 1);
}
