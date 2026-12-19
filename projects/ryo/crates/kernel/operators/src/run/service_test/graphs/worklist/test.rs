//! Rows, transitions and expected answers exported from the original finite-lattice cases.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::{
    operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::WorklistArguments,
    prepare::types::PlanInput, run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use serde::Deserialize;

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/graphs/worklist/test.rs";
const FIXTURE: &str = include_str!("../../../../../tests/fixtures/run/worklist.capture");

#[derive(Deserialize)]
struct Case {
    name: String,
    keyed: bool,
    words: Vec<String>,
    roots: Vec<[u64; 3]>,
    edges: Vec<[u64; 6]>,
    lattice: Vec<[u64; 2]>,
    rows: Option<Vec<Vec<u64>>>,
    count: Option<usize>,
    error: Option<String>,
}
fn name(text: &str) -> ColumnName {
    text.to_owned().into()
}
fn schema<const N: usize>(roles: [(&str, CellKind); N]) -> Shape {
    roles
        .map(|(field, kind)| ShapeColumn {
            name: name(field),
            kind,
        })
        .to_vec()
        .into()
}
fn table<const N: usize>(shape: &Shape, data: &[[u64; N]]) -> TestTable {
    TestTable::from_rows(
        shape,
        &data.iter().map(<[u64; N]>::as_slice).collect::<Vec<_>>(),
    )
}
fn declaration(keyed: bool) -> OperatorCall {
    OperatorCall::Worklist(WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: name("root"),
        state: name("state"),
        source: name("src"),
        destination: name("dst"),
        order: name("ord"),
        before: name("before"),
        after: name("after"),
        output: name("reached"),
        lower: name("lower"),
        upper: name("upper"),
        root_keys: if keyed { vec![name("key")] } else { vec![] },
        edge_keys: if keyed { vec![name("group")] } else { vec![] },
        written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
    })
}
fn execute(case: &Case, guarded: bool) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let ids: Vec<_> = case
        .words
        .iter()
        .map(|word| {
            u64::from(u32::from(
                fixture_words.intern(&mut dict, word.as_bytes().into()),
            ))
        })
        .collect();
    let id = |n: u64| {
        *ids.get(usize::try_from(n).unwrap())
            .expect("original named state")
    };
    let number = CellKind::Number;
    let symbol = CellKind::Symbol;
    let shapes = [
        schema([("key", number), ("root", number), ("state", symbol)]),
        schema([
            ("group", number),
            ("src", number),
            ("dst", number),
            ("ord", number),
            ("before", symbol),
            ("after", symbol),
        ]),
        schema([("lower", symbol), ("upper", symbol)]),
    ];
    let roots = case
        .roots
        .iter()
        .map(|&[group, root, state]| [group, root, id(state)])
        .collect::<Vec<_>>();
    let edges = case
        .edges
        .iter()
        .map(|&[group, src, dst, ord, before, after]| [group, src, dst, ord, id(before), id(after)])
        .collect::<Vec<_>>();
    let lattice = case
        .lattice
        .iter()
        .map(|&[lo, hi]| [id(lo), id(hi)])
        .collect::<Vec<_>>();
    let [left, right, levels] = &shapes;
    let tables = vec![
        table(left, &roots),
        table(right, &edges),
        table(levels, &lattice),
    ];
    let sources = [0, 1, 2].map(|i: u32| PlanInput::Relation(i.into()));
    let call = declaration(case.keyed);
    let guards = ["state", "before", "lower"].map(super::super::test::self_match);
    let consumers = [0_u32, 1, 2].map(|node| PlanInput::Node(node.into()));
    let steps = if guarded {
        vec![
            (&guards[0], std::slice::from_ref(&sources[0])),
            (&guards[1], std::slice::from_ref(&sources[1])),
            (&guards[2], std::slice::from_ref(&sources[2])),
            (&call, &consumers),
        ]
    } else {
        vec![(&call, &sources[..])]
    };
    let mut worker = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &steps,
        &shapes,
        tables,
        Off,
        dict,
    )?;
    match test_worker::execute(&mut worker)? {
        NodeTable::Materialized(result) => {
            let mut rows = result.rows_as_words();
            for row in &mut rows {
                let [.., before, after] = row.as_mut_slice() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                for state in [before, after] {
                    *state = u64::try_from(
                        ids.iter()
                            .position(|word| word == state)
                            .expect("published original state"),
                    )
                    .unwrap();
                }
            }
            Ok(rows)
        }
        NodeTable::Empty => Ok(vec![]),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}

fn input_fault([root, edge, lattice]: [bool; 3]) -> OperatorFault {
    let data = Case {
        name: String::new(),
        keyed: false,
        words: ["a", "u", "[", "(", "*"].map(str::to_owned).into(),
        roots: vec![[0, 1, if root { 2 } else { 0 }]],
        edges: vec![[0, 1, 1, 0, if edge { 3 } else { 0 }, 0]],
        lattice: vec![[1, 0], if lattice { [4, 4] } else { [0, 0] }],
        rows: None,
        count: None,
        error: None,
    };
    execute(&data, true).expect_err("at least one supplied row has an invalid regular expression")
}

#[test]
fn input_fault_order() {
    let roots = input_fault([true, false, false]);
    let edges = input_fault([false, true, false]);
    let lattice = input_fault([false, false, true]);
    assert!(matches!(
        (&roots, &edges, &lattice),
        (
            OperatorFault::InvalidPattern(_),
            OperatorFault::InvalidPattern(_),
            OperatorFault::InvalidPattern(_)
        )
    ));
    assert_ne!(roots, edges);
    assert_ne!(roots, lattice);
    assert_ne!(edges, lattice);
    crate::cases::check(
        SOURCE,
        "the_edges_fault_comes_before_the_lattices_and_the_roots",
        &[edges, lattice],
        &[
            input_fault([true, true, true]),
            input_fault([true, false, true]),
        ],
    );
}

pub(super) fn check(source: &str, fixture: &str, case_count: usize, refused: bool) {
    let cases: Vec<Case> = serde_json::from_str(fixture).expect("original worklist input schema");
    assert_eq!(cases.len(), case_count, "original worklist case count");
    for case in cases
        .into_iter()
        .filter(|case| case.error.is_some() == refused)
    {
        let actual = execute(&case, false);
        match (case.rows, case.count, case.error.as_deref()) {
            (Some(rows), None, None) => crate::cases::check(source, &case.name, &Ok(rows), &actual),
            (None, Some(count), None) => crate::cases::check(
                source,
                &case.name,
                &Ok(count),
                &actual.map(|rows| rows.len()),
            ),
            (None, None, Some("DuplicateOrder")) => crate::cases::check(
                source,
                &case.name,
                &Err(OperatorFault::DuplicateOrder),
                &actual,
            ),
            (None, None, Some("NotALattice")) => crate::cases::check(
                source,
                &case.name,
                &Err(OperatorFault::NotALattice),
                &actual,
            ),
            _ => panic!("unknown frozen outcome"),
        }
    }
}
#[test]
fn succeeds() {
    check(SOURCE, FIXTURE, 13, false);
}
#[test]
fn refuses() {
    check(SOURCE, FIXTURE, 13, true);
}
