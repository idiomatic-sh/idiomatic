//! Unit tests for cross-rule multi-query CSE: base-projection unfolding and projection-widening.
use super::interface::CseServicePort;
use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::lower_fixture;
use crate::cases_test::lower_fixture::pack_rule;
use crate::cases_test::prepare;
use crate::expansion::types::RuleEmit;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::LowerRequest;
use crate::lower::types::PackPrograms;
use crate::lower::types::SchemaResolution;
use crate::lower::types::{LogicalInputs, StepNodes};
use instrumentation::Off;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{PreparedNode, PreparedOverview};
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;

#[test]
fn projection_widening_merges_syntax_scans_and_isolates_text_column() {
    let r0 = ALPHA_ROOT_QUERY;
    let r1 = "let a = select x.id as root_id, x.file from \"syntax-tree\" as x where x.kind = \"alpha-root\";\n\
              let b = select y.id, y.file, y.span from \"syntax-tree\" as y where y.kind = \"alpha-root\";\n\
              let j = select b.file, b.span from a as a join b as b on a.root_id = b.id;\n\
              emit j subject \"file\" key(\"span\");";
    let r2 = "let t = select id, file, span, text from \"syntax-tree\" where kind = \"alpha-root\";\n\
              emit t subject \"file\" key(\"span\");";

    let log = TestEventLog::default();
    let service = lower_fixture::recording_lower_service(&log);
    let point = "ryo_plan::lower::concepts::cse::service::build_widen_plan";
    assert_eq!(count_enters(&log.events(), point), 0);
    let pack = PackPrograms {
        rules: vec![
            pack_rule(0, "r0", r0),
            pack_rule(1, "r1", r1),
            pack_rule(2, "r2", r2),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 3);
    let rules = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
        cases::worker_rule(2, 2, None, BindingSlice::Ordinary),
    ];
    {
        let logical = service.logical(&plan, &rules);
        let inputs = LogicalInputs::from(&logical);
        let program = service.program(&inputs);
        let prepare = prepare::preparation(Off);
        let mut dict =
            InternServicePort::layer(&prepare::symbols(Off), &FrozenDictionary::default());
        let prepared = prepare
            .prepare(&program, &[], &mut dict)
            .expect("merged CSE program must prepare cleanly");
        let step_map: &StepNodes = logical.as_ref();

        let total_nodes = usize::from(PreparedOverview::from(&prepared).node_count);
        let mut filtered_base_scans = 0_usize;
        let mut text_reading_scans = 0_usize;
        for idx in 0..total_nodes {
            let nid = PlanNodeId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if let OperatorCall::Select(select) = PreparedNode::from((&prepared, nid)).call
                && select.sources.len() == 1_usize
                && matches!(select.condition, RowCondition::Tested(_))
            {
                filtered_base_scans += 1;
                let shape = PreparedNode::from((&prepared, nid)).shape;
                if shape.as_ref().iter().any(|col| col.name.as_ref() == "text") {
                    text_reading_scans += 1;
                }
            }
        }
        assert_eq!(
            filtered_base_scans, 2,
            "r0, r1.a, and r1.b must share one widened non-text scan while r2 stays isolated"
        );
        assert_eq!(
            text_reading_scans, 1,
            "only r2's scan may project the expensive text column"
        );

        let r0_emit_node = step_map[(
            BindingNumber(Count::from(0_usize)),
            match &plan.rules[0].emit {
                RuleEmit::Written(written) => written.step,
                RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        )];
        assert!(usize::try_from(u32::from(r0_emit_node)).unwrap_or(usize::MAX) < total_nodes);
    }
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn projection_widening_preserves_distinct_projection_via_wrapper() {
    let r0 = ALPHA_ROOT_QUERY;
    let r1 = "let d = select file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
              emit d subject \"file\" key(\"span\");";

    let service = lower_fixture::lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", r0), pack_rule(1, "r1", r1)],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 2);
    let rules = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    {
        let logical = service.logical(&plan, &rules);
        let inputs = LogicalInputs::from(&logical);
        let program = service.program(&inputs);
        let prepare = prepare::preparation(Off);
        let mut dict =
            InternServicePort::layer(&prepare::symbols(Off), &FrozenDictionary::default());
        let prepared = prepare
            .prepare(&program, &[], &mut dict)
            .expect("merged Distinct-wrapper program must prepare cleanly");
        let step_map: &StepNodes = logical.as_ref();

        let r0_emit = step_map[(
            BindingNumber(Count::from(0_usize)),
            match &plan.rules[0].emit {
                RuleEmit::Written(written) => written.step,
                RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        )];
        let r1_emit = step_map[(
            BindingNumber(Count::from(1_usize)),
            match &plan.rules[1].emit {
                RuleEmit::Written(written) => written.step,
                RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        )];
        assert_ne!(r0_emit, r1_emit);
        assert_eq!(
            PreparedNode::from((&prepared, r0_emit))
                .shape
                .as_ref()
                .len(),
            3
        );
        assert_eq!(
            PreparedNode::from((&prepared, r1_emit))
                .shape
                .as_ref()
                .len(),
            2
        );
        assert_eq!(PreparedNode::from((&prepared, r1_emit)).inputs, &[r0_emit]);
    }
}

#[test]
fn wrapper_projection_maps_aliased_columns_onto_widened_scan() {
    check(&super::factory::new(
        Off,
        crate::lower::concepts::canonical::factory::new(Off),
    ));
}
fn check(owner: &impl CseServicePort) {
    let orig = SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(3_usize),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: ColumnName::from("root_id".to_owned()),
                value: PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from("id".to_owned()),
                    alias: SourceAlias::Unwritten,
                }),
            }]
            .into(),
        ),
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let wrapped = Option::<OperatorCall>::from(owner.build_wrapper_projection(&orig))
        .expect("items select must build wrapper");
    let OperatorCall::Select(select) = wrapped else {
        panic!("wrapper must be a Select");
    };
    assert_eq!(select.sources.len(), 1);
    assert_eq!(select.sources[0].step, StepNumber::from(0_usize));
    assert!(matches!(select.condition, RowCondition::Every));
    let mut all = orig;
    all.columns = SelectedColumns::All;
    assert_eq!(
        owner.build_wrapper_projection(&all),
        SchemaResolution::Unresolved
    );
}

#[test]
fn consumer_with_unqualified_literal_cannot_directly_reuse_widened_scan() {
    // Rule 0 scans (id, file) and its consumer projects `id, file, "span" as "tag"` (a literal
    // fallback because `span` is absent from `h`, while still preserving the unique key `id` so
    // the old code would have taken `WidenReuse::Direct`). Rule 1 scans the same predicate
    // projecting (id, file, span). Widening MUST insert a wrapper projection for Rule 0's scan on
    // top of the widened scan so `h` never exposes `span` to the consumer.
    let r0 = "let h = select id, file from \"syntax-tree\" where kind = \"alpha-root\";\n\
              let tagged = select id, file, \"span\" as \"tag\" from h;\n\
              emit tagged subject \"file\" key(\"tag\");";
    let r1 = "let h = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
              emit h subject \"file\" key(\"span\");";

    let service = lower_fixture::lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", r0), pack_rule(1, "r1", r1)],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 2);

    let rules = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    {
        let logical = service.logical(&plan, &rules);
        let inputs = LogicalInputs::from(&logical);
        let program = service.program(&inputs);
        let prepare = prepare::preparation(Off);
        let mut dict =
            InternServicePort::layer(&prepare::symbols(Off), &FrozenDictionary::default());
        let prepared = prepare
            .prepare(&program, &[], &mut dict)
            .expect("merged program must prepare cleanly");
        let step_map: &StepNodes = logical.as_ref();

        let r0_h_step = plan.rules[0]
            .steps
            .iter()
            .position(|call| matches!(call, OperatorCall::Select(_)))
            .expect("rule 0 scan step");
        let r0_h_node = step_map[(
            BindingNumber(Count::from(0_usize)),
            StepNumber::from(r0_h_step),
        )];
        let r1_h_step = plan.rules[1]
            .steps
            .iter()
            .position(|call| matches!(call, OperatorCall::Select(_)))
            .expect("rule 1 scan step");
        let r1_h_node = step_map[(
            BindingNumber(Count::from(1_usize)),
            StepNumber::from(r1_h_step),
        )];
        let h_cols = PreparedNode::from((&prepared, r0_h_node)).shape.as_ref();
        assert_eq!(
            h_cols.len(),
            2,
            "rule 0 scan must keep its 2-column wrapper shape so `span` is not captured"
        );
        assert!(
            !h_cols.iter().any(|col| col.name.as_ref() == "span"),
            "wrapper shape must not expose widened column `span` to literal-fallback consumer"
        );
        assert_eq!(
            PreparedNode::from((&prepared, r0_h_node)).inputs,
            &[r1_h_node],
            "rule 0's wrapper must read the shared widened scan"
        );
    }
}

#[test]
fn pair_projection_widening_merges_aliased_base_joins_across_rules() {
    let r0 = "let edges = select l.parent as outer, l.child as inner, l.field as field, l.ordinal as ordinal, r.kind as kind, r.file as file, r.span as span from \"syntax-child\" as l join \"syntax-tree\" as r on l.parent = r.id where r.kind = \"alpha-root\";\n\
              emit edges subject \"file\" key(\"span\");";
    let r1 = "let links = select a.parent as parent, a.child as child, a.field as field, b.kind as kind, b.file as file, b.span as span from \"syntax-child\" as a join \"syntax-tree\" as b on a.parent = b.id where b.kind = \"alpha-root\";\n\
              emit links subject \"file\" key(\"span\");";
    let r2 = "let texted = select a.parent as parent, a.child as child, b.text as text, b.file as file, b.span as span from \"syntax-child\" as a join \"syntax-tree\" as b on a.parent = b.id where b.kind = \"alpha-root\";\n\
              emit texted subject \"file\" key(\"span\");";

    let service = lower_fixture::lower_service();
    let pack = PackPrograms {
        rules: vec![
            pack_rule(0, "r0", r0),
            pack_rule(1, "r1", r1),
            pack_rule(2, "r2", r2),
        ],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 3);

    let rules = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
        cases::worker_rule(2, 2, None, BindingSlice::Ordinary),
    ];
    let logical = service.logical(&plan, &rules);
    let inputs = LogicalInputs::from(&logical);
    let program = service.program(&inputs);
    let prep = prepare::preparation(Off);
    let mut dict = InternServicePort::layer(&prepare::symbols(Off), &FrozenDictionary::default());
    let prepared = prep
        .prepare(&program, &[], &mut dict)
        .expect("merged pair-widened program must prepare cleanly");

    let total_nodes = usize::from(PreparedOverview::from(&prepared).node_count);
    let mut two_source_joins = 0_usize;
    let mut text_reading_joins = 0_usize;
    for idx in 0..total_nodes {
        let nid = PlanNodeId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        if let OperatorCall::Select(select) = PreparedNode::from((&prepared, nid)).call
            && select.sources.len() == 2_usize
        {
            two_source_joins += 1;
            let shape = PreparedNode::from((&prepared, nid)).shape;
            if shape.as_ref().iter().any(|col| col.name.as_ref() == "text") {
                text_reading_joins += 1;
            }
        }
    }
    assert_eq!(
        two_source_joins, 2,
        "r0 and r1 must share one widened non-text two-source base join while r2 stays isolated"
    );
    assert_eq!(
        text_reading_joins, 1,
        "only r2's join may project the expensive text column"
    );
}
