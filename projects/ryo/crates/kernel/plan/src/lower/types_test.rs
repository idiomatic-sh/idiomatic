//! Sibling type proofs for `lower/types.rs` wrappers and conversions.

use crate::cases;
use crate::cases_test::lower_fixture;
use crate::expansion::types::EmitSubject;
use crate::expansion::types::RuleRole;
use crate::lower::errors::PackAlias;
use crate::lower::errors::PlanError;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::UnplannedLine;
use crate::lower::errors::UnplannedPack;
use crate::lower::errors::WrittenText;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BaseAlias;
use crate::lower::types::BindingNodes;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::ContextObservation;
use crate::lower::types::ContextValue;
use crate::lower::types::LowerRequest;
use crate::lower::types::ObservationProducer;
use crate::lower::types::PackPrograms;
use crate::lower::types::RuleContext;
use crate::lower::types::StepNodes;
use crate::partition::types::RuleCut;
use crate::partition::types::RuleSlice;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

#[test]
fn lower_value_wrappers_round_trip() {
    let subject = EmitSubject::from(String::from("file"));
    assert_eq!(subject.as_ref(), "file");
    assert_eq!(String::from(subject), "file");

    let alias = PackAlias::from(String::from("producer 0"));
    assert_eq!(alias.as_ref(), "producer 0");
    assert_eq!(String::from(alias), "producer 0");

    let value = ContextValue::from(String::from("cell"));
    assert_eq!(value.as_ref(), "cell");
    assert_eq!(String::from(value), "cell");

    let base = BaseAlias::from(9_u32);
    assert_eq!(u32::from(base), 9_u32);

    let binding = BindingNumber(Count::from(1_usize));
    let map = StepNodes::from(BTreeMap::from([(binding, vec![PlanNodeId::from(3_u32)])]));
    assert_eq!(
        map[(binding, StepNumber::from(0_usize))],
        PlanNodeId::from(3_u32)
    );
}

#[test]
fn binding_lookup_borrows_the_original_nodes_and_distinguishes_empty_from_absent() {
    let empty = BindingNumber(Count::from(0_usize));
    let shared = BindingNumber(Count::from(1_usize));
    let missing = BindingNumber(Count::from(2_usize));
    let sequence = vec![PlanNodeId::from(7_u32), PlanNodeId::from(3_u32)];
    let address = sequence.as_ptr();
    let map = StepNodes::from(BTreeMap::from([(empty, Vec::new()), (shared, sequence)]));
    assert_eq!(
        BindingNodes::from((&map, empty)),
        BindingNodes::Present(&[])
    );
    assert_eq!(BindingNodes::from((&map, missing)), BindingNodes::Absent);
    let BindingNodes::Present(steps) = BindingNodes::from((&map, shared)) else {
        panic!("expected the shared binding");
    };
    assert_eq!(steps.as_ptr(), address);
    assert_eq!(steps, &[PlanNodeId::from(7_u32), PlanNodeId::from(3_u32)]);
    assert_eq!(
        map[(shared, StepNumber::from(1_usize))],
        PlanNodeId::from(3_u32)
    );
}

#[test]
fn producer_alias_order_independent_emitter_and_scope_only_cut() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let ok_prod = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
observe roots as \"seen-roots\";
emit roots subject \"file\" key(\"span\");";
    let bad_prod = "\
let x = select id, file, span from missing_step;
emit x subject \"file\" key(\"span\");";
    let observer_src = "\
let items = select id, file, span from seen_roots;
emit items subject \"file\" key(\"span\");";
    let independent_src = "\
let files = select file from \"filesystem.file\";
emit files subject \"file\" key(\"file\");";

    let mut prod0 = lower_fixture::pack_rule(0, "p0", ok_prod);
    prod0.role = RuleRole::Observed;
    let mut prod1 = lower_fixture::pack_rule(1, "p1", bad_prod);
    prod1.role = RuleRole::Observed;
    let mut observer = lower_fixture::pack_rule(2, "obs", observer_src);
    observer.context = RuleContext {
        parameters: BTreeMap::new(),
        tables: Vec::new(),
        observations: vec![ContextObservation {
            name: ObservationName::from(String::from("seen_roots")),
            columns: vec![
                ColumnName::from(String::from("id")),
                ColumnName::from(String::from("file")),
                ColumnName::from(String::from("span")),
            ],
            producers: vec![
                ObservationProducer {
                    rule: RuleOrdinal::from(0_u32),
                    output: ObservationName::from(String::from("seen-roots")),
                },
                ObservationProducer {
                    rule: RuleOrdinal::from(1_u32),
                    output: ObservationName::from(String::from("seen-roots")),
                },
            ],
        }],
    };
    let independent = lower_fixture::pack_rule(3, "indep", independent_src);

    let plan = service.lower(LowerRequest {
        packs: &[PackPrograms {
            rules: vec![prod0, prod1, observer, independent],
            fragments: lower_fixture::parse_modules(&[]),
        }],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert_eq!(
        plan.rules.len(),
        1,
        "independent emitting rule must survive"
    );
    assert_eq!(plan.rules[0].rule, RuleOrdinal::from(3_u32));
    assert!(
        matches!(plan.rules[0].cut, RuleCut::ProjectOnly),
        "filesystem.file-only rule must be ProjectOnly"
    );
    assert_eq!(plan.rules[0].slice, RuleSlice::Unsliced);
    assert_eq!(plan.unplanned.len(), 1);
    assert_eq!(plan.unplanned[0].rule, RuleOrdinal::from(2_u32));
    assert!(matches!(
        plan.unplanned[0].reason,
        PlanError::UnplannedPack(_)
    ));
    let rendered = plan.unplanned[0].reason.to_string();
    assert!(
        rendered.contains("unplanned producer 1"),
        "failing second producer must be aliased producer 1, got: {rendered}"
    );
}

#[test]
fn logical_merges_equal_steps_at_different_local_indices_and_concat_arg0_reads_right() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let q_short = "\
let a = select id, file, span, kind from \"syntax-tree\" where kind = \"alpha-root\";
emit a subject \"file\" key(\"span\");";
    let q_padded = "\
let pad = select id, file, span, kind from \"syntax-tree\" where kind = \"beta-row\";
let a = select id, file, span, kind from \"syntax-tree\" where kind = \"alpha-root\";
let u = union(left=pad, right=a);
emit u subject \"file\" key(\"span\");";
    let plan = service.lower(LowerRequest {
        packs: &[
            PackPrograms {
                rules: vec![lower_fixture::pack_rule(0, "short", q_short)],
                fragments: lower_fixture::parse_modules(&[]),
            },
            PackPrograms {
                rules: vec![lower_fixture::pack_rule(1, "padded", q_padded)],
                fragments: lower_fixture::parse_modules(&[]),
            },
        ],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let short_idx = plan.rules[0].steps.len() - 1;
    let padded_a_idx = plan.rules[1].steps.len() - 2;
    let bindings = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    let nodes = StepNodes::from(service.logical(&plan, &bindings));
    assert_eq!(
        nodes[(
            BindingNumber(Count::from(0_usize)),
            StepNumber::from(short_idx)
        )],
        nodes[(
            BindingNumber(Count::from(1_usize)),
            StepNumber::from(padded_a_idx)
        )],
        "equal select steps at different local step numbers must merge to one PlanNodeId"
    );

    let concat_q = "\
let a = select id, file, span, kind from \"syntax-tree\" where kind = \"alpha-root\";
let b = select id, file, span, text from \"syntax-tree\" where kind = \"alpha-item\";
let j = select l.file, l.span, concat(r.text, l.kind) as label from a as l join b as r on l.id = r.id;
emit j subject \"file\" key(\"span\");";
    let concat_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("concat-arg0", concat_q)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        concat_plan.unplanned.is_empty(),
        "{:?}",
        concat_plan.unplanned
    );
    let right_marked_semijoin = concat_plan.rules[0].steps.iter().any(|call| {
        if let OperatorCall::Select(args) = call {
            matches!(
                args.probe,
                ryo_operators::operands::types::ProbeMark::Probed(_)
            )
        } else {
            false
        }
    });
    assert!(
        !right_marked_semijoin,
        "right column read as concat argument 0 must prevent semijoin probe-only marking"
    );
}

#[test]
fn pack_alias_and_written_text_roundtrip() {
    let alias = PackAlias::from(String::from("producer 0"));
    assert_eq!(alias.as_ref(), "producer 0");
    assert_eq!(String::from(alias.clone()), "producer 0");

    let text = WrittenText::from(String::from("missing-step"));
    assert_eq!(text.as_ref(), "missing-step");
    assert_eq!(String::from(text.clone()), "missing-step");

    let pack = UnplannedPack {
        lines: vec![UnplannedLine {
            alias,
            reason: PlanLoweringError::UnknownStep(text),
        }],
    };
    assert_eq!(pack.lines.len(), 1);
}
