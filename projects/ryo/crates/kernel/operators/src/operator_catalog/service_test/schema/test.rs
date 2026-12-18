//! Verify the archived authoring catalog and its actual prepared and evaluated column layouts.
#![cfg(test)]
use crate::operator_catalog::concepts::operator_bindings;
use crate::prepare::types::PreparedNode;
use crate::{
    cases, operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::OperatorLookup, operator_catalog::types::OperatorName,
    prepare::types::PlanInput, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::collections::BTreeSet;

const METADATA: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/metadata/use_case_test.rs";
const SCHEMA: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/schema/test.rs";

/// Author-facing build-139 order. Join is authored and lowered to Select. Base is internal.
const AUTHORING: &[&str] = &[
    "span-between",
    "span-bounds",
    "source-matches",
    "render-syntax",
    "fits-rendered",
    "replace",
    "ordered-match",
    "as-of",
    "ordered-dfs",
    "worklist",
    "select",
    "project",
    "extend",
    "join",
    "union",
    "intersection",
    "difference",
    "antijoin",
    "group-count",
    "group-digest",
    "group-min",
    "group-max",
    "group-ordinal",
    "capture",
    "words",
    "rank",
    "axis",
    "rows",
    "closure",
    "follow",
    "cycles",
    "order",
    "prefixes",
    "subtree-class",
];

#[test]
fn authoring_catalog() {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let observed: Vec<_> = catalog
        .operators()
        .iter()
        .map(|&kind| {
            let word = <&str>::from(catalog.word(kind));
            assert!(
                matches!(catalog.find(word.into()), OperatorLookup::Named(value) if value == kind)
            );
            word
        })
        .collect();
    cases::check(
        METADATA,
        "every_public_operator_has_its_registered_description_and_example",
        &AUTHORING,
        &observed.as_slice(),
    );
    assert_eq!(<&str>::from(catalog.word(OperatorName::Select)), "select");
    assert!(matches!(
        catalog.find("base".into()),
        OperatorLookup::Unknown
    ));
}

fn executable_shapes(size: u32) -> usize {
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let shape = test_operations::schema();
    let mut distinct = BTreeSet::new();
    for call in test_operations::calls() {
        let kind = catalog.name(&call);
        let mut work = test_operations::workload(kind, size, Off).expect("admit fixture");
        let actual_call = PreparedNode::from((&work.plan, work.node)).call;
        let count = if kind == OperatorName::Base {
            1
        } else {
            catalog.inputs(actual_call).0.len()
        };
        let expected = catalog
            .shape(actual_call, &vec![&shape; count])
            .expect("catalog shape");
        assert_eq!(
            PreparedNode::from((&work.plan, work.node)).shape,
            &expected,
            "{kind:?} prepared"
        );
        match test_worker::execute(&mut work).expect("run each concrete fixture") {
            NodeTable::Materialized(table) => {
                assert!(
                    table
                        .names()
                        .eq(expected.as_ref().iter().map(|col| col.name.as_ref())),
                    "{kind:?} names"
                );
                assert_eq!(
                    usize::from(table.width()),
                    expected.as_ref().len(),
                    "{kind:?} width"
                );
                for (index, column) in expected.as_ref().iter().enumerate() {
                    assert_eq!(
                        table.kind(u32::try_from(index).unwrap().into()),
                        column.kind,
                        "{kind:?} {index}"
                    );
                }
            }
            NodeTable::Empty => {} // A stopped node retains its schema in the prepared program.
            NodeTable::Absent => panic!("{kind:?}: missing result"),
        }
        assert!(distinct.insert(<&str>::from(catalog.word(kind))));
    }
    distinct.len()
}

#[test]
fn empty_and_populated_shapes() {
    for (size, label) in [
        (0, "all_empty_operator_shapes_match_evaluation"),
        (4, "all_populated_operator_shapes_match_evaluation"),
    ] {
        cases::check(SCHEMA, label, &34, &executable_shapes(size));
    }
}

#[test]
fn missing_hosted_source() {
    let call = crate::test_streams::project(&["key"]);
    let shape = test_operations::schema();
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &call,
        [PlanInput::Hosted(0.into())],
        &[shape],
        vec![],
        Off,
    )
    .unwrap();
    let fault = test_worker::execute(&mut work).expect_err("host withheld");
    cases::check(
        SCHEMA,
        "hosted_without_its_request_source_refuses_at_the_real_owner",
        &OperatorFault::Withheld(0.into()),
        &fault,
    );
}
