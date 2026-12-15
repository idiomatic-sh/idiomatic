//! Unit tests for step-phase classification, crossing interning, merging, and prepare faults.
use super::interface::BindingMergeServicePort;
use super::service::{effective_cut, engine_supply, step_phase};
use super::types::{BindingSlot, EngineSupply, MergedBuild, PublishedEntry, StepPhase};
use crate::bind::interface::BindServicePort as _;
use crate::bind::service as bind;
use crate::bind::service::{bindings, crossings, cut, emit, node};
use crate::bind::types::{BindLanguage, BindRequest, BoundCrossing, BoundKey};
use crate::cases::{MockLower, MockPrepare, base, catalog_rel};
use crate::load::types::{CompactPlannedRule, PoolStepIndex, RuleRefusal};
use crate::selection::interface::SelectionServicePort as _;
use crate::selection::types::BindParts;
use crate::{cases, lower_fixture};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::{
    ColumnSet, CompareService, FunctionItems, KernelsService, LogicalNode, OperatorCall,
    OperatorCatalogService, OperatorFault, OperatorItems, PlanInput, PlanInputList, PlanNodeId,
    Prepare as _, PrepareService, PreparedProgram, RelationInput, RuleOrdinal, StepNumber,
    StepScope, SubjectScope,
};
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::{
    BaseAlias, BindingNumber, BindingSlice, GivenBase, PlannedRule, RuleEmit, StepNodes,
    UnplannedRule, WorkerRule,
};
use ryo_plan::partition::types::{
    Crossing, CrossingBound, CrossingKey, Cut, FileSlice, KeyBytes, RuleCut, RuleSlice,
};
use ryo_relations::CatalogService;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextLookup};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Build a single-crossing `RuleCut::Split`.
fn single_crossing_cut(column: u32, keys: Vec<CrossingKey>) -> RuleCut {
    RuleCut::Split(Cut {
        steps: vec![StepScope::PerFile],
        crossing: vec![Crossing {
            step: StepNumber::from(0_usize),
            columns: ColumnSet(Box::new([ColumnNumber::from(column)])),
            keys,
            bound: CrossingBound::All,
            subject: SubjectScope::AllRows,
            shape: cases::file_span_shape(),
        }],
        emit: StepScope::CrossFile,
    })
}

/// Build a `PreparedProgram` with valid dense ordinal 0 and refused dense ordinal 1.
fn prepared_with_partial_fault_on_second() -> PreparedProgram {
    let real = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(OperatorItems::all(), Off),
            CompareService::new(FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let mut graph = ryo_operators::prepare::service::logical_program();
    let (rel0, missing) = (RelationInput::from(0_u32), RelationInput::from(99_u32));
    ryo_operators::prepare::service::input(
        &mut graph,
        PlanInput::Relation(rel0),
        cases::file_span_shape(),
    );
    let (ok_call, bad_call) = (OperatorCall::Base(rel0), OperatorCall::Base(missing));
    let (ok_in, bad_in) = ([PlanInput::Relation(rel0)], [PlanInput::Relation(missing)]);
    let n0 = ryo_operators::prepare::service::node(
        &mut graph,
        LogicalNode {
            call: &ok_call,
            inputs: PlanInputList(&ok_in),
            scope: StepScope::PerFile,
        },
    );
    let n1 = ryo_operators::prepare::service::node(
        &mut graph,
        LogicalNode {
            call: &bad_call,
            inputs: PlanInputList(&bad_in),
            scope: StepScope::PerFile,
        },
    );
    ryo_operators::prepare::service::emit(
        &mut graph,
        RuleOrdinal::from(0_u32),
        n0,
        ColumnNumber::from(0_u32),
    );
    ryo_operators::prepare::service::emit(
        &mut graph,
        RuleOrdinal::from(1_u32),
        n1,
        ColumnNumber::from(0_u32),
    );
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    real.prepare(&graph, &[], &mut dict)
        .unwrap_or_else(|err| panic!("{err}"))
}

#[test]
fn crossings_equal_tip() {
    assert_eq!(
        engine_supply(Relation::FilesystemFile),
        EngineSupply::Filesystem
    );
    assert_eq!(
        engine_supply(Relation::FilesystemLine),
        EngineSupply::Filesystem
    );
    assert_eq!(
        engine_supply(Relation::Function),
        EngineSupply::LanguageOrCatalog
    );
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let cut0 = single_crossing_cut(
        0,
        vec![
            CrossingKey {
                column: ColumnNumber::from(0_u32),
                text: KeyBytes::from(TextBytes::from(&b"alpha-key"[..])),
            },
            CrossingKey {
                column: ColumnNumber::from(1_u32),
                text: KeyBytes::from(TextBytes::from(&b"beta-key"[..])),
            },
        ],
    );
    let cut1 = single_crossing_cut(
        1,
        vec![CrossingKey {
            column: ColumnNumber::from(1_u32),
            text: KeyBytes::from(TextBytes::from(&b"alpha-key"[..])),
        }],
    );
    let input = RelationInput::from(0_u32);
    let mut r0 = cases::local_rule(ord0, vec![OperatorCall::Base(input)], 0);
    r0.cut = cut0;
    let mut r1 = cases::local_rule(ord1, vec![OperatorCall::Base(input)], 0);
    r1.cut = cut1;
    let loaded = lower_fixture::build_programs(vec![catalog_rel(Relation::Function)], vec![r0, r1]);
    let [b0, b1] = [0_usize, 1].map(|i| BindingNumber(Count::from(i)));
    let lang = cases::sample_language();
    let workers = [
        cases::ordinary_worker(ord0, b0),
        cases::ordinary_worker(ord1, b1),
    ];
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let bound = crate::factory::new(BindParts {
        lower: MockLower::empty(lower_fixture::real_lower()),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            ryo_symbols::factory::new(Off),
        ),
        catalog: CatalogService,
        dictionaries: ryo_symbols::factory::new(Off),
        instruments: Off,
    })
    .binder()
    .bind(
        &loaded,
        BindRequest {
            language: BindLanguage::Claimed(&lang),
            bindings: &workers,
            kind_words: &[],
        },
        &mut words,
    );
    let TextLookup::Found(alpha_id) = LookupServicePort::find(
        &ryo_symbols::factory::new(Off),
        &words,
        TextBytes::from(&b"alpha-key"[..]),
    ) else {
        panic!("alpha-key")
    };
    let TextLookup::Found(beta_id) = LookupServicePort::find(
        &ryo_symbols::factory::new(Off),
        &words,
        TextBytes::from(&b"beta-key"[..]),
    ) else {
        panic!("beta-key")
    };
    let expected = [BoundCrossing {
        keys: Box::new([
            BoundKey {
                column: ColumnNumber::from(0_u32),
                word: alpha_id,
            },
            BoundKey {
                column: ColumnNumber::from(1_u32),
                word: beta_id,
            },
        ]),
    }];
    assert_eq!(crossings(&bound, b0), expected);
    assert_eq!(crossings(&bound, b0)[0].keys[0].word, alpha_id);
    assert_eq!(crossings(&bound, b0)[0].keys[1].word, beta_id);
    assert_eq!(crossings(&bound, b1)[0].keys[0].word, alpha_id);
}

#[test]
fn a_failed_prepare_refuses_the_binding() {
    let [ord_bad, ord_miss, ord_ok] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let loaded = lower_fixture::load_plan(
        cases::make_plan(
            vec![
                catalog_rel(Relation::Function),
                catalog_rel(Relation::PackageDependency),
            ],
            vec![
                cases::local_rule(
                    ord_miss,
                    vec![OperatorCall::Base(RelationInput::from(1_u32))],
                    0,
                ),
                cases::local_rule(
                    ord_ok,
                    vec![OperatorCall::Base(RelationInput::from(0_u32))],
                    0,
                ),
            ],
            vec![UnplannedRule {
                rule: ord_bad,
                reason: PlanError::MissingEmit,
            }],
        ),
        &[ord_bad, ord_miss, ord_ok],
        &[],
    )
    .programs;
    let [b_bad, b_miss, b_a0, b_a1] = [0_usize, 1, 2, 3].map(|i| BindingNumber(Count::from(i)));
    let workers = [
        cases::ordinary_worker(ord_bad, b_bad),
        cases::ordinary_worker(ord_miss, b_miss),
        cases::ordinary_worker(ord_ok, b_a0),
        cases::ordinary_worker(ord_ok, b_a1),
    ];
    let lang = cases::sample_language();
    let prep_err = MockPrepare::default();
    cases::lock(&prep_err.answers).push_back(Err(OperatorFault::LiteralRowWidth));
    let bound_err =
        lower_fixture::bind_with(&loaded, BindLanguage::Claimed(&lang), &workers, prep_err);
    assert_eq!(
        crate::bind::service::reads(&bound_err, b_bad)
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("missing query emit")
    );
    assert_eq!(
        crate::bind::service::reads(&bound_err, b_miss)
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("package-dependency needs closed project facts")
    );
    assert_eq!(
        crate::bind::service::reads(&bound_err, b_a0)
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("literal row width")
    );
    assert_eq!(
        crate::bind::service::reads(&bound_err, b_a1)
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("literal row width")
    );
    assert_eq!(bindings(&bound_err, ord_ok), []);

    let prep_partial = MockPrepare::default();
    cases::lock(&prep_partial.answers).push_back(Ok(prepared_with_partial_fault_on_second()));
    let bound_partial = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        prep_partial,
    );
    assert_eq!(bindings(&bound_partial, ord_ok), &[b_a0]);
    let ok_reads = bind::reads(&bound_partial, b_a0).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(ok_reads.filled[0].relation, Relation::Function);
    assert_eq!(emit(&bound_partial, b_a0).node, PlanNodeId::from(0_u32));
    assert_eq!(crossings(&bound_partial, b_a0), []);
    assert!(matches!(
        crate::bind::service::reads(&bound_partial, b_a1),
        Err(RuleRefusal::Operator(_))
    ));
}

#[test]
fn compact_planned_rule_slice_phases() {
    let ord = RuleOrdinal::from(0_u32);
    let split_cut = single_crossing_cut(
        0,
        vec![CrossingKey {
            column: ColumnNumber::from(0_u32),
            text: KeyBytes::from(TextBytes::from(&b"k"[..])),
        }],
    );
    let file_slice = RuleSlice::Sliced(FileSlice {
        relations: vec![Relation::PackageDependency],
        steps: vec![StepScope::PerFile, StepScope::PerFile],
    });
    let compact_planned = CompactPlannedRule {
        rule: ord,
        step_indices: Box::new([0_u32, 1_u32].map(PoolStepIndex)),
        emit: RuleEmit::Written(cases::simple_emit(StepNumber::from(1_usize))),
        cut: split_cut.clone(),
        slice: file_slice.clone(),
        scopes: vec![StepScope::PerFile, StepScope::CrossFile],
    };
    assert!(matches!(
        effective_cut(&compact_planned, BindingSlice::FileSlice),
        RuleCut::FileLocal
    ));
    assert_eq!(
        step_phase(
            &compact_planned,
            &split_cut,
            BindingSlice::Ordinary,
            Count::from(1_usize),
        ),
        StepPhase::Closed
    );
    assert_eq!(
        step_phase(
            &compact_planned,
            &RuleCut::FileLocal,
            BindingSlice::FileSlice,
            Count::from(1_usize),
        ),
        StepPhase::File
    );
}

#[test]
fn bound_plan_shares_equal_steps() {
    let ord = RuleOrdinal::from(0_u32);
    let split_cut = single_crossing_cut(
        0,
        vec![CrossingKey {
            column: ColumnNumber::from(0_u32),
            text: KeyBytes::from(TextBytes::from(&b"k"[..])),
        }],
    );
    let file_slice = RuleSlice::Sliced(FileSlice {
        relations: vec![Relation::PackageDependency],
        steps: vec![StepScope::PerFile, StepScope::PerFile],
    });
    let planned = PlannedRule {
        rule: ord,
        steps: vec![base(0), base(1)],
        emit: RuleEmit::Written(cases::simple_emit(StepNumber::from(1_usize))),
        cut: split_cut,
        slice: file_slice,
        scopes: vec![StepScope::PerFile, StepScope::CrossFile],
    };
    let loaded = lower_fixture::build_programs(
        vec![
            catalog_rel(Relation::Function),
            catalog_rel(Relation::PackageDependency),
        ],
        vec![planned],
    );
    let lower = MockLower::empty(lower_fixture::real_lower());
    let [b_ord, b_lay] = [0_usize, 1].map(|idx| BindingNumber(Count::from(idx)));
    let lang = cases::sample_language();
    let workers = [
        cases::ordinary_worker(ord, b_ord),
        WorkerRule {
            rule: ord,
            given: vec![GivenBase {
                relation: RelationInput::from(1_u32),
                alias: BaseAlias::from(7_u32),
            }],
            binding: b_lay,
            slice: BindingSlice::FileSlice,
        },
    ];
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let binder = crate::factory::new(BindParts {
        lower: lower.clone(),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            ryo_symbols::factory::new(Off),
        ),
        catalog: CatalogService,
        dictionaries: ryo_symbols::factory::new(Off),
        instruments: Off,
    })
    .binder();
    let req = BindRequest {
        language: BindLanguage::Claimed(&lang),
        bindings: &workers,
        kind_words: &[],
    };
    let bound = binder.bind(&loaded, req, &mut words);
    let (s0, s1) = (StepNumber::from(0_usize), StepNumber::from(1_usize));
    assert_eq!(bindings(&bound, ord), &[b_ord, b_lay]);
    assert_eq!(node(&bound, b_ord, s0), node(&bound, b_lay, s0));
    assert_ne!(node(&bound, b_ord, s1), node(&bound, b_lay, s1));
    assert!(
        matches!(cut(&bound, b_ord), RuleCut::Split(_)) && !crossings(&bound, b_ord).is_empty()
    );
    assert!(
        matches!(cut(&bound, b_lay), RuleCut::FileLocal) && crossings(&bound, b_lay).is_empty()
    );
    assert_eq!(emit(&bound, b_lay).node, node(&bound, b_lay, s1));
    assert_eq!(
        cases::lock(&lower.trace().workers)[0][1].given[0].alias,
        BaseAlias::from(7_u32)
    );
}

#[test]
fn publish_entries_keeps_refusals_and_declines_an_unresolved_attempt() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()), &kit);
}
fn check(owner: &impl BindingMergeServicePort, kit: &Recorder) {
    let rule = RuleOrdinal::from(9_u32);
    let binding = BindingNumber(0.into());
    let slots = vec![
        BindingSlot::Refused {
            rule,
            binding,
            refusal: RuleRefusal::Plan(PlanError::MissingEmit),
        },
        BindingSlot::Attempted {
            rule,
            binding: BindingNumber(1.into()),
            dense: 0.into(),
        },
    ];
    let build = MergedBuild {
        prepared: Err(OperatorFault::MissingInput),
        nodes: StepNodes::from(BTreeMap::new()),
        dense_ordinals: None,
        slice_plan: None,
    };

    let expected = [
        ExpectedEntry::MissingEmit(rule, binding),
        ExpectedEntry::Unresolved(rule, BindingNumber(1.into())),
    ];
    assert_eq!(owner.publish_entries(slots, Vec::new(), &build), expected);
    let recording = kit.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_programs::bind::concepts::merge::service::publish_entries"].calls,
        1
    );
}

/// An exact refused publication, including original order and lack of a read split.
#[derive(Debug)]
enum ExpectedEntry {
    /// Earlier plan refusal.
    MissingEmit(RuleOrdinal, BindingNumber),
    /// Attempt with no surviving worker.
    Unresolved(RuleOrdinal, BindingNumber),
}
impl PartialEq<ExpectedEntry> for PublishedEntry {
    fn eq(&self, other: &ExpectedEntry) -> bool {
        let (rule, binding) = match other {
            ExpectedEntry::MissingEmit(rule, binding)
                if matches!(
                    self.entry.result,
                    Err(RuleRefusal::Plan(PlanError::MissingEmit))
                ) =>
            {
                (rule, binding)
            }
            ExpectedEntry::Unresolved(rule, binding)
                if matches!(self.entry.result, Err(RuleRefusal::NoEngineSchema)) =>
            {
                (rule, binding)
            }
            ExpectedEntry::MissingEmit(..) | ExpectedEntry::Unresolved(..) => return false,
        };
        self.entry.binding == *binding && self.entry.rule == *rule && self.tail_split.is_none()
    }
}
