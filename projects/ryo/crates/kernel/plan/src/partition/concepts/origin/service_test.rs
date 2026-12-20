//! Unit tests for backward node-origin tracing, join-equivalence origin, and cycle safety.

use crate::cases;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::RuleEmit;
use crate::expansion::types::{Steps, StepsInner};
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::LowerRequest;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::origin::interface::OriginServicePort;
use ryo_relations::catalog::types::NodeExtent;
use ryo_relations::catalog::types::RelationLookup;

use crate::partition::concepts::origin::types::AxisOrientation;
use crate::partition::types::{CrossingBound, NodeDemand, RuleCut};
use instrumentation::Off;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;

use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;
use std::collections::HashMap;

#[test]
fn node_origin_and_axis_orientation_classify_directions_and_demands() {
    assert_eq!(
        Option::<AxisOrientation>::from(setup::origin(Off).axis_orientation(Direction::Ancestor)),
        Some(AxisOrientation::Ancestor)
    );
    assert_eq!(
        Option::<AxisOrientation>::from(setup::origin(Off).axis_orientation(Direction::Descendant)),
        Some(AxisOrientation::Descendant)
    );
    let single = NodeDemand::Column {
        step: StepNumber::from(0_usize),
        column: ColumnNumber::from(0_u32),
        keys: Vec::new(),
    };
    assert!(matches!(
        setup::origin(Off).union_demands(super::types::NodeDemands(vec![single])),
        NodeDemand::Column { .. }
    ));

    let pack = lower_fixture::single_pack(
        "r0",
        "let e = select parent, child from \"syntax-child\";\nemit e subject \"parent\" key(\"child\");",
    );
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(
        Option::<NodeExtent>::from(
            setup::origin(Off).native_child_extent(&expanded.steps, StepNumber::from(0_usize))
        ),
        Some(NodeExtent::Own)
    );
    let local = vec![Locality::Local; expanded.steps[..].len()];
    let origin = Option::<NodeDemand>::from(setup::origin(Off).node_origin(
        &expanded.steps,
        &local,
        StepNumber::from(0_usize),
        ColumnNumber::from(0_u32),
    ));
    assert!(origin.is_some());
}

#[test]
fn select_node_origin_follows_join_equality_to_narrower_wide_source() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    // `root_children` is Wide (Children of `alpha-root`s).
    // `child_nodes` joins Wide `root_children` with Local `syntax-tree` on `l.child = r.id`,
    // projecting `r.id` (from Local `syntax-tree`!).
    // Downstream `grand_children` joins `child_nodes` with `syntax-child` on `parent = r.id`.
    // With A3, `child_nodes.id` traces through `l.child = r.id` to `Children(roots)`, NOT all of `syntax-tree`!
    let query = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let deps = select source, target, span from \"source-dependency\";
let wide_roots = select l.id, l.file, l.span from roots as l join deps as r on l.file = r.source;
let root_children = select l.file, l.span, e.child from wide_roots as l join \"syntax-child\" as e on l.id = e.parent;
let child_nodes = select r.id, l.file, l.span from root_children as l join \"syntax-tree\" as r on l.child = r.id;
let all_nodes = select id from \"syntax-tree\";
let desc = axis(from=child_nodes, relation=\"syntax-child\", direction=child, domain=all_nodes);
emit desc subject \"file\" key(\"span\");";

    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("join-equiv-origin", query)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let RuleCut::Split(cut) = &plan.rules[0].cut else {
        panic!("expected Split cut");
    };
    let edge_crossing = cut
        .crossing
        .iter()
        .find(|cross| {
            matches!(
                cross.shape.as_ref(),
                [first, second, ..]
                    if first.name.as_ref() == "parent" && second.name.as_ref() == "child"
            )
        })
        .expect("syntax-child crossing");
    let CrossingBound::KeyedBy { column, nodes } = &edge_crossing.bound else {
        panic!("expected KeyedBy bound, got {:?}", edge_crossing.bound);
    };
    assert_eq!(*column, ColumnNumber::from(0_u32));
    // Must contain `Children(...)` traced from `root_children.child`, rather than an unfiltered `Base(syntax-tree)` column.
    let has_children = match nodes {
        NodeDemand::Children(..) => true,
        NodeDemand::Union(parts) => parts
            .iter()
            .any(|part| matches!(part, NodeDemand::Children(..))),
        NodeDemand::Column { .. } | NodeDemand::Below(..) | NodeDemand::Above(..) => false,
    };
    assert!(
        has_children,
        "join-equivalence tracing must resolve r.id via l.child = r.id to Children(..), got {nodes:?}"
    );
}

#[test]
fn node_origin_cycle_guard_terminates_cleanly() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::origin::service::node_origin";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::columns(log.clone()),
        log.clone(),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl OriginServicePort) {
    let node_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from(String::from("id")),
        kind: CellKind::Node,
    }]);
    let alias_l = SourceAlias::Written(AliasName::from(String::from("l")));
    let alias_r = SourceAlias::Written(AliasName::from(String::from("r")));
    // Synthetic cyclic graph: step 0 references step 0 via join equality `l.id = r.id` while Wide.
    let cyclic_select = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: alias_l.clone(),
            },
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: alias_r.clone(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: ColumnName::from(String::from("id")),
                value: PlanExpression::Column(ExpressionColumn {
                    alias: alias_l.clone(),
                    column: ColumnName::from(String::from("id")),
                }),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: alias_l,
                    column: ColumnName::from(String::from("id")),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: alias_r,
                    column: ColumnName::from(String::from("id")),
                })),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let steps = Steps(StepsInner {
        calls: vec![cyclic_select],
        readers: vec![vec![StepNumber::from(0_usize)]],
        inputs: vec![vec![StepNumber::from(0_usize), StepNumber::from(0_usize)]],
        shapes: vec![node_shape],
        emitted: vec![ryo_tree::tree_read::types::Presence::Absent],
        emits: HashMap::new(),
        bases: vec![Vec::new()],
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory: RelationLookup::NotARelation,
    });
    let local = vec![Locality::Wide];
    assert_eq!(
        Option::<NodeDemand>::from(service.node_origin(
            &steps,
            &local,
            StepNumber::from(0_usize),
            ColumnNumber::from(0_u32)
        )),
        None
    );
}
