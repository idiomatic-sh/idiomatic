//! Unit tests for partition column lookup and shape matching helpers.
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use crate::partition::concepts::columns::types::{ShapeMatch, SubjectUse};
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;

use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::NameText;
use ryo_table::table::types::ShapeColumn;

#[test]
fn column_lookup_and_shape_matching_resolve_by_name() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("id")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
    ]);
    assert_eq!(
        Option::<ColumnNumber>::from(
            setup::columns(Off).find_column_index(&shape, NameText::from("file"))
        ),
        Some(ColumnNumber::from(1_u32))
    );
    assert_eq!(
        Option::<CellKind>::from(
            setup::columns(Off).find_column_kind(&shape, NameText::from("id"))
        ),
        Some(CellKind::Node)
    );
    assert_eq!(
        Option::<&ShapeColumn>::from(
            setup::columns(Off).shape_column(&shape, ColumnNumber::from(0_u32))
        )
        .map(|col| col.kind),
        Some(CellKind::Node)
    );
    assert_eq!(
        setup::columns(Off).same_column_names(&shape, &shape),
        ShapeMatch::Same
    );
}

#[test]
fn propagate_file_subject_back_to_the_input() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::columns::service::compute_subject_scopes";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(log.clone()));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl ColumnsServicePort) {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule = RuleOrdinal::from(0_u32);
    assert_eq!(
        service
            .compute_subject_scopes(
                &expanded.steps,
                rule,
                &crate::partition::concepts::columns::types::StepSet::default(),
            )
            .0,
        [
            SubjectUse::File(ColumnNumber::from(3_u32)),
            SubjectUse::File(ColumnNumber::from(1_u32))
        ]
    );
}
