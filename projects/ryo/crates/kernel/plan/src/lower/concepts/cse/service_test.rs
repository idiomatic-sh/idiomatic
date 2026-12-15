//! Unit tests for cross-rule multi-query CSE: base-projection unfolding and projection-widening.

use crate::cases::{
    ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves, lower_service, pack_rule,
    parse_modules, recording_lower_service, sample_kinds, worker_rule,
};
use crate::lower::concepts::cse::service::build_wrapper_projection;
use crate::lower::interface::Lower as _;
use crate::lower::service::node;
use crate::lower::types::{BindingNumber, BindingSlice, LowerRequest, PackPrograms};
use ryo_operators::{
    CountMark, ExpressionColumn, OperatorCall, PlanExpression, PlanNodeId, ProbeMark, RowCondition,
    SelectArguments, SelectItem, SelectSource, SelectedColumns, SourceAlias, StepNumber,
};
use ryo_table::{ColumnName, Count};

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
    let service = recording_lower_service(log.clone());
    let point = "ryo_plan::lower::concepts::cse::service::build_widen_plan";
    assert_eq!(count_enters(&log.events(), point), 0);
    let pack = PackPrograms {
        rules: vec![
            pack_rule(0, "r0", r0),
            pack_rule(1, "r1", r1),
            pack_rule(2, "r2", r2),
        ],
        fragments: parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 3);
    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 1, None, BindingSlice::Ordinary),
        worker_rule(2, 2, None, BindingSlice::Ordinary),
    ];
    service.logical(&plan, &rules, |program, step_map| {
        let prepare = ryo_operators::PrepareService::new(
            ryo_operators::KernelsService::new(
                &ryo_operators::OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    instrumentation::Off,
                ),
                ryo_operators::CompareService::new(
                    ryo_operators::FunctionItems::all(),
                    instrumentation::Off,
                ),
                ryo_symbols::factory::new(instrumentation::Off),
                instrumentation::Off,
            ),
            ryo_symbols::factory::new(instrumentation::Off),
            instrumentation::Off,
        );
        let mut dict = ryo_symbols::intern::interface::InternServicePort::layer(
            &ryo_symbols::factory::new(instrumentation::Off),
            &ryo_symbols::lookup::types::FrozenDictionary::default(),
        );
        let prepared = ryo_operators::Prepare::prepare(&prepare, program, &[], &mut dict)
            .expect("merged CSE program must prepare cleanly");

        let total_nodes = usize::from(ryo_operators::prepare::service::node_count(&prepared));
        let mut filtered_base_scans = 0_usize;
        let mut text_reading_scans = 0_usize;
        for idx in 0..total_nodes {
            let nid = PlanNodeId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if let OperatorCall::Select(select) =
                ryo_operators::prepare::service::call(&prepared, nid)
                && select.sources.len() == 1_usize
                && matches!(select.condition, RowCondition::Tested(_))
            {
                filtered_base_scans += 1;
                let shape = ryo_operators::prepare::service::shape(&prepared, nid);
                if ryo_table::table::service::columns(shape)
                    .iter()
                    .any(|col| col.name.as_ref() == "text")
                {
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

        let r0_emit_node = node(
            &step_map,
            BindingNumber(Count::from(0_usize)),
            match &plan.rules[0].emit {
                crate::lower::types::RuleEmit::Written(written) => written.step,
                crate::lower::types::RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        );
        assert!(usize::try_from(u32::from(r0_emit_node)).unwrap_or(usize::MAX) < total_nodes);
    });
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn projection_widening_preserves_distinct_projection_via_wrapper() {
    let r0 = ALPHA_ROOT_QUERY;
    let r1 = "let d = select file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
              emit d subject \"file\" key(\"span\");";

    let service = lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", r0), pack_rule(1, "r1", r1)],
        fragments: parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 2);
    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    service.logical(&plan, &rules, |program, step_map| {
        let prepare = ryo_operators::PrepareService::new(
            ryo_operators::KernelsService::new(
                &ryo_operators::OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    instrumentation::Off,
                ),
                ryo_operators::CompareService::new(
                    ryo_operators::FunctionItems::all(),
                    instrumentation::Off,
                ),
                ryo_symbols::factory::new(instrumentation::Off),
                instrumentation::Off,
            ),
            ryo_symbols::factory::new(instrumentation::Off),
            instrumentation::Off,
        );
        let mut dict = ryo_symbols::intern::interface::InternServicePort::layer(
            &ryo_symbols::factory::new(instrumentation::Off),
            &ryo_symbols::lookup::types::FrozenDictionary::default(),
        );
        let prepared = ryo_operators::Prepare::prepare(&prepare, program, &[], &mut dict)
            .expect("merged Distinct-wrapper program must prepare cleanly");

        let r0_emit = node(
            &step_map,
            BindingNumber(Count::from(0_usize)),
            match &plan.rules[0].emit {
                crate::lower::types::RuleEmit::Written(written) => written.step,
                crate::lower::types::RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        );
        let r1_emit = node(
            &step_map,
            BindingNumber(Count::from(1_usize)),
            match &plan.rules[1].emit {
                crate::lower::types::RuleEmit::Written(written) => written.step,
                crate::lower::types::RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        );
        assert_ne!(r0_emit, r1_emit);
        assert_eq!(
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(
                &prepared, r0_emit
            ))
            .len(),
            3
        );
        assert_eq!(
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(
                &prepared, r1_emit
            ))
            .len(),
            2
        );
        assert_eq!(
            ryo_operators::prepare::service::inputs(&prepared, r1_emit),
            &[r0_emit]
        );
    });
}

#[test]
fn wrapper_projection_maps_aliased_columns_onto_widened_scan() {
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
    let wrapped = build_wrapper_projection(&orig).expect("items select must build wrapper");
    let OperatorCall::Select(select) = wrapped else {
        panic!("wrapper must be a Select");
    };
    assert_eq!(select.sources.len(), 1);
    assert_eq!(select.sources[0].step, StepNumber::from(0_usize));
    assert!(matches!(select.condition, RowCondition::Every));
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

    let service = lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", r0), pack_rule(1, "r1", r1)],
        fragments: parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 2);

    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    service.logical(&plan, &rules, |program, step_map| {
        let prepare = ryo_operators::PrepareService::new(
            ryo_operators::KernelsService::new(
                &ryo_operators::OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    instrumentation::Off,
                ),
                ryo_operators::CompareService::new(
                    ryo_operators::FunctionItems::all(),
                    instrumentation::Off,
                ),
                ryo_symbols::factory::new(instrumentation::Off),
                instrumentation::Off,
            ),
            ryo_symbols::factory::new(instrumentation::Off),
            instrumentation::Off,
        );
        let mut dict = ryo_symbols::intern::interface::InternServicePort::layer(
            &ryo_symbols::factory::new(instrumentation::Off),
            &ryo_symbols::lookup::types::FrozenDictionary::default(),
        );
        let prepared = ryo_operators::Prepare::prepare(&prepare, program, &[], &mut dict)
            .expect("merged program must prepare cleanly");

        let r0_h_step = plan.rules[0]
            .steps
            .iter()
            .position(|call| matches!(call, OperatorCall::Select(_)))
            .expect("rule 0 scan step");
        let r0_h_node = node(
            &step_map,
            BindingNumber(Count::from(0_usize)),
            StepNumber::from(r0_h_step),
        );
        let r1_h_step = plan.rules[1]
            .steps
            .iter()
            .position(|call| matches!(call, OperatorCall::Select(_)))
            .expect("rule 1 scan step");
        let r1_h_node = node(
            &step_map,
            BindingNumber(Count::from(1_usize)),
            StepNumber::from(r1_h_step),
        );
        let h_cols = ryo_table::table::service::columns(ryo_operators::prepare::service::shape(
            &prepared, r0_h_node,
        ));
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
            ryo_operators::prepare::service::inputs(&prepared, r0_h_node),
            &[r1_h_node],
            "rule 0's wrapper must read the shared widened scan"
        );
    });
}
