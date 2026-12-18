//! All six original ordered-existence plan shapes evaluated through Prepare and Run.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::{
    cases, compare::types::Comparator, compare::types::PlanExpression,
    compare::types::RowComparison, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, test_streams,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/ordered_existence/item_test.rs";
/// Eight original semantic-child rows (parent, child, ordinal); all carry one field and file.
const EDGES: [[u64; 3]; 8] = [
    [1, 2, 0],
    [1, 3, 2],
    [1, 4, 2],
    [1, 5, 1],
    [6, 7, 5],
    [8, 9, 3],
    [8, 10, 3],
    [8, 11, 4],
];
const MAXIMA: [usize; 4] = [1, 2, 4, 7];
const MINIMA: [usize; 4] = [0, 4, 5, 6];

/// The marked source was semantic-child with node, node, number, symbol and file columns.
fn edges_shape() -> Shape {
    [
        ("parent", CellKind::Node),
        ("child", CellKind::Node),
        ("ordinal", CellKind::Number),
        ("field", CellKind::Symbol),
        ("file", CellKind::File),
    ]
    .map(|(name, kind)| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    })
    .to_vec()
    .into()
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Consumer {
    Anti,
    Shared,
}

/// Complete answers of the antijoin and its optional independent reader.
#[derive(Debug, PartialEq, Eq)]
struct Observed {
    /// Source rows retained by the antijoin, in original order.
    retained: Vec<Vec<u64>>,
    /// Parents returned by the shared downstream projection.
    shared: Vec<Vec<u64>>,
}
/// Build the literal self-join, select, distinct projection, and antijoin from the original fixture.
/// Request the added downstream reader separately when the select is shared.
fn evaluate(
    input: &[[u64; 3]],
    comparator: Comparator,
    ordered: &str,
    key: &[&str],
    consumer: Consumer,
) -> Result<Observed, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let source = PlanInput::Relation(0.into());
    let join = test_streams::join(
        "parent",
        "parent",
        &[
            ("parent", "l", "parent"),
            ("child", "l", "child"),
            ("ordinal", "l", "ordinal"),
            ("other", "r", ordered),
        ],
    );
    let select = test_streams::select(PlanExpression::Compare(RowComparison {
        comparator,
        left: Box::new(test_streams::column(ordered)),
        right: Box::new(test_streams::column("other")),
    }));
    let removed = test_streams::project(&["parent", "child", "ordinal"]);
    let keys: Vec<_> = key.iter().map(|&name| name.to_owned().into()).collect();
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: keys.clone(),
        right_on: keys,
    });
    let shared = test_streams::project(&["parent"]);
    let join_inputs = [source, source];
    let predicate_source = [test_streams::node(0)];
    let matched = [test_streams::node(1)];
    let anti_inputs = [source, test_streams::node(2)];
    let mut steps = vec![
        (&join, join_inputs.as_slice()),
        (&select, predicate_source.as_slice()),
        (&removed, matched.as_slice()),
        (&anti, anti_inputs.as_slice()),
    ];
    if consumer == Consumer::Shared {
        steps.push((&shared, matched.as_slice()));
    }
    let shape = edges_shape();
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let field = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"field".as_slice().into()),
    ));
    let rows = input
        .iter()
        .map(|&[parent, child, order]| [parent, child, order, field, 0])
        .collect::<Vec<_>>();
    let table = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[u64; 5]>::as_slice).collect::<Vec<_>>(),
    );
    let mut work = crate::test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &steps,
        &[shape],
        vec![table],
        Off,
        dictionary,
    )?;
    let survivors = test_streams::output(&mut work, 3)?;
    for row in &survivors {
        assert!(matches!(row.as_slice(),[_,_,_,spelling,0] if *spelling==field));
    }
    let shared_rows = if consumer == Consumer::Shared {
        test_streams::output(&mut work, 4)?
    } else {
        Vec::new()
    };
    Ok(Observed {
        retained: survivors.into_iter().map(|row| row[..3].to_vec()).collect(),
        shared: shared_rows,
    })
}

#[test]
fn domain_physical_plan_collections_rewrites_ordered_existence_item_test_succeeds()
-> Result<(), OperatorFault> {
    let full = &["parent", "child", "ordinal"][..];
    for (label, cmp, order, key, consumer, ids, second) in [
        (
            "an_ordered_existence_shape_probes_its_source",
            Comparator::Less,
            "ordinal",
            full,
            Consumer::Anti,
            &MAXIMA[..],
            vec![],
        ),
        (
            "a_greater_than_order_keeps_the_least",
            Comparator::Greater,
            "ordinal",
            full,
            Consumer::Anti,
            &MINIMA[..],
            vec![],
        ),
        (
            "an_order_column_not_proven_a_number_declines",
            Comparator::Less,
            "child",
            full,
            Consumer::Anti,
            &[3, 4, 7][..],
            vec![],
        ),
        (
            "a_select_another_node_reads_declines",
            Comparator::Less,
            "ordinal",
            full,
            Consumer::Shared,
            &MAXIMA[..],
            vec![vec![1], vec![8]],
        ),
        (
            "a_non_strict_order_declines",
            Comparator::LessOrEqual,
            "ordinal",
            full,
            Consumer::Anti,
            &[][..],
            vec![],
        ),
        (
            "an_antijoin_key_without_the_order_declines",
            Comparator::Less,
            "ordinal",
            &["parent", "child"][..],
            Consumer::Anti,
            &MAXIMA[..],
            vec![],
        ),
    ] {
        let expected = ids
            .iter()
            .map(|&index| EDGES[index].to_vec())
            .collect::<Vec<_>>();
        cases::check(
            SOURCE,
            label,
            &Observed {
                retained: expected,
                shared: second,
            },
            &evaluate(&EDGES, cmp, order, key, consumer)?,
        );
    }
    Ok(())
}

#[test]
fn repeated_parent_child_distinguishes_the_shorter_antijoin_key() -> Result<(), OperatorFault> {
    let mut extra = EDGES.to_vec();
    extra.push([1, 2, 3]);
    let full = evaluate(
        &extra,
        Comparator::Less,
        "ordinal",
        &["parent", "child", "ordinal"],
        Consumer::Anti,
    )?
    .retained;
    let short = evaluate(
        &extra,
        Comparator::Less,
        "ordinal",
        &["parent", "child"],
        Consumer::Anti,
    )?
    .retained;
    assert_eq!(full, [vec![6, 7, 5], vec![8, 11, 4], vec![1, 2, 3]]);
    assert_eq!(short, [vec![6, 7, 5], vec![8, 11, 4]]);
    Ok(())
}
