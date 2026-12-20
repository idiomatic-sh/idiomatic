//! Unit tests for step-phase classification, crossing interning, merging, and prepare faults.
use super::interface::BindingMergeServicePort;
use super::types::EffectiveCut;
use crate::bind::concepts::binding_merge::types::GraphReuse;
use crate::bind::concepts::binding_merge::types::PublishedReads;
use crate::bind::types::BoundBindingsView;
use crate::bind::types::BoundCrossingsView;
use crate::bind::types::BoundCutView;
use crate::bind::types::BoundEmitView;
use crate::bind::types::BoundNodeView;
use crate::bind::types::BoundReadsView;
use crate::load::types::Programs;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;

use super::types::BindingSlot;
use super::types::EngineSupply;
use super::types::MergedBuild;
use super::types::PublishedEntry;
use super::types::StepPhase;
use crate::bind::interface::BindServicePort as _;

use crate::bind::types::BindLanguage;
use crate::bind::types::BindRequest;
use crate::bind::types::BoundCrossing;
use crate::bind::types::BoundKey;
use crate::cases;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::cases::base;
use crate::cases::catalog_rel;
use crate::composition::BindParts;
use crate::load::errors::RuleRefusal;
use crate::load::types::CompactPlannedRule;
use crate::load::types::PoolStepIndex;
use crate::lower_fixture;
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::BaseAlias;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::GivenBase;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::UnplannedRule;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::Crossing;
use ryo_plan::partition::types::CrossingBound;
use ryo_plan::partition::types::CrossingKey;
use ryo_plan::partition::types::Cut;
use ryo_plan::partition::types::FileSlice;
use ryo_plan::partition::types::KeyBytes;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;

use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextLookup;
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
    let real = crate::prepare::preparation(crate::composition::symbols(Off), Off);
    let mut graph = LogicalProgram::default();
    let (rel0, missing) = (RelationInput::from(0_u32), RelationInput::from(99_u32));
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut graph,
        PlanInput::Relation(rel0),
        cases::file_span_shape(),
    );
    let (ok_call, bad_call) = (OperatorCall::Base(rel0), OperatorCall::Base(missing));
    let (ok_in, bad_in) = ([PlanInput::Relation(rel0)], [PlanInput::Relation(missing)]);
    let n0 = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut graph,
        LogicalNode {
            call: &ok_call,
            inputs: PlanInputList(&ok_in),
            scope: StepScope::PerFile,
        },
    );
    let n1 = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut graph,
        LogicalNode {
            call: &bad_call,
            inputs: PlanInputList(&bad_in),
            scope: StepScope::PerFile,
        },
    );
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).emit(
        &mut graph,
        RuleOrdinal::from(0_u32),
        n0,
        ColumnNumber::from(0_u32),
    );
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).emit(
        &mut graph,
        RuleOrdinal::from(1_u32),
        n1,
        ColumnNumber::from(0_u32),
    );
    let mut dict = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    real.prepare(&graph, &[], &mut dict)
        .unwrap_or_else(|err| panic!("{err}"))
}

#[test]
fn filesystem_relations_have_engine_supply() {
    assert_eq!(
        EngineSupply::from(Relation::FilesystemFile),
        EngineSupply::Filesystem
    );
    assert_eq!(
        EngineSupply::from(Relation::FilesystemLine),
        EngineSupply::Filesystem
    );
    assert_eq!(
        EngineSupply::from(Relation::Function),
        EngineSupply::LanguageOrCatalog
    );
}

fn crossing_programs(ord0: RuleOrdinal, ord1: RuleOrdinal) -> Programs {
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
    lower_fixture::build_programs(vec![catalog_rel(Relation::Function)], vec![r0, r1])
}

#[test]
fn crossings_equal_tip() {
    let [ord0, ord1] = [0_u32, 1].map(RuleOrdinal::from);
    let loaded = crossing_programs(ord0, ord1);
    let [b0, b1] = [0_usize, 1].map(|i| BindingNumber(Count::from(i)));
    let lang = cases::sample_language();
    let workers = [
        cases::ordinary_worker(ord0, b0),
        cases::ordinary_worker(ord1, b1),
    ];
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let bound = crate::composition::bind(BindParts {
        lower: MockLower::empty(lower_fixture::real_lower()),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            crate::composition::symbols(Off),
        ),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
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
        &crate::composition::symbols(Off),
        &words,
        TextBytes::from(&b"alpha-key"[..]),
    ) else {
        panic!("alpha-key")
    };
    let TextLookup::Found(beta_id) = LookupServicePort::find(
        &crate::composition::symbols(Off),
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
    assert_eq!(
        BoundCrossingsView::from((&bound, b0))
            .0
            .expect("recorded program metadata"),
        expected
    );
    assert_eq!(
        BoundCrossingsView::from((&bound, b0))
            .0
            .expect("recorded program metadata")[0]
            .keys[0]
            .word,
        alpha_id
    );
    assert_eq!(
        BoundCrossingsView::from((&bound, b0))
            .0
            .expect("recorded program metadata")[0]
            .keys[1]
            .word,
        beta_id
    );
    assert_eq!(
        BoundCrossingsView::from((&bound, b1))
            .0
            .expect("recorded program metadata")[0]
            .keys[0]
            .word,
        alpha_id
    );
}

fn partial_programs(ord_bad: RuleOrdinal, ord_miss: RuleOrdinal, ord_ok: RuleOrdinal) -> Programs {
    lower_fixture::load_plan(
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
    .programs
}

#[test]
fn a_failed_prepare_refuses_the_binding() {
    let [ord_bad, ord_miss, ord_ok] = [0_u32, 1, 2].map(RuleOrdinal::from);
    let loaded = partial_programs(ord_bad, ord_miss, ord_ok);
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
        BoundReadsView::from((&bound_err, b_bad))
            .0
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("missing query emit")
    );
    assert_eq!(
        BoundReadsView::from((&bound_err, b_miss))
            .0
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("package-dependency needs closed project facts")
    );
    assert_eq!(
        BoundReadsView::from((&bound_err, b_a0))
            .0
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("literal row width")
    );
    assert_eq!(
        BoundReadsView::from((&bound_err, b_a1))
            .0
            .err()
            .map(ToString::to_string)
            .as_deref(),
        Some("literal row width")
    );
    assert_eq!(BoundBindingsView::from((&bound_err, ord_ok)).0, []);

    let prep_partial = MockPrepare::default();
    cases::lock(&prep_partial.answers).push_back(Ok(prepared_with_partial_fault_on_second()));
    let bound_partial = lower_fixture::bind_with(
        &loaded,
        BindLanguage::Claimed(&lang),
        &workers,
        prep_partial,
    );
    assert_eq!(BoundBindingsView::from((&bound_partial, ord_ok)).0, &[b_a0]);
    let ok_reads = BoundReadsView::from((&bound_partial, b_a0))
        .0
        .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(ok_reads.filled[0].relation, Relation::Function);
    assert_eq!(
        BoundEmitView::from((&bound_partial, b_a0))
            .0
            .expect("recorded program metadata")
            .node,
        PlanNodeId::from(0_u32)
    );
    assert_eq!(
        BoundCrossingsView::from((&bound_partial, b_a0))
            .0
            .expect("recorded program metadata"),
        []
    );
    assert!(matches!(
        BoundReadsView::from((&bound_partial, b_a1)).0,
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
        EffectiveCut::from((&compact_planned, BindingSlice::FileSlice)).0,
        RuleCut::FileLocal
    ));
    assert_eq!(
        StepPhase::from((
            &compact_planned,
            &split_cut,
            BindingSlice::Ordinary,
            Count::from(1_usize)
        )),
        StepPhase::Closed
    );
    assert_eq!(
        StepPhase::from((
            &compact_planned,
            &RuleCut::FileLocal,
            BindingSlice::FileSlice,
            Count::from(1_usize)
        )),
        StepPhase::File
    );
}

fn sliced_programs(ord: RuleOrdinal) -> Programs {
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
    lower_fixture::build_programs(
        vec![
            catalog_rel(Relation::Function),
            catalog_rel(Relation::PackageDependency),
        ],
        vec![planned],
    )
}

#[test]
fn bound_plan_shares_equal_steps() {
    let ord = RuleOrdinal::from(0_u32);
    let loaded = sliced_programs(ord);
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
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let binder = crate::composition::bind(BindParts {
        lower: lower.clone(),
        prepare: lower_fixture::scripted_prepare(
            MockPrepare::default(),
            crate::composition::symbols(Off),
        ),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(Off),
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
    assert_eq!(BoundBindingsView::from((&bound, ord)).0, &[b_ord, b_lay]);
    assert_eq!(
        BoundNodeView::from((&bound, b_ord, s0))
            .0
            .expect("recorded program metadata"),
        BoundNodeView::from((&bound, b_lay, s0))
            .0
            .expect("recorded program metadata")
    );
    assert_ne!(
        BoundNodeView::from((&bound, b_ord, s1))
            .0
            .expect("recorded program metadata"),
        BoundNodeView::from((&bound, b_lay, s1))
            .0
            .expect("recorded program metadata")
    );
    assert!(
        matches!(
            BoundCutView::from((&bound, b_ord))
                .0
                .expect("recorded program metadata"),
            RuleCut::Split(_)
        ) && !BoundCrossingsView::from((&bound, b_ord))
            .0
            .expect("recorded program metadata")
            .is_empty()
    );
    assert!(
        matches!(
            BoundCutView::from((&bound, b_lay))
                .0
                .expect("recorded program metadata"),
            RuleCut::FileLocal
        ) && BoundCrossingsView::from((&bound, b_lay))
            .0
            .expect("recorded program metadata")
            .is_empty()
    );
    assert_eq!(
        BoundEmitView::from((&bound, b_lay))
            .0
            .expect("recorded program metadata")
            .node,
        BoundNodeView::from((&bound, b_lay, s1))
            .0
            .expect("recorded program metadata")
    );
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
        reuse: GraphReuse::Fresh,
    };

    let expected = [
        ExpectedEntry::MissingEmit(rule, binding),
        ExpectedEntry::Unresolved(rule, BindingNumber(1.into())),
    ];
    assert_eq!(
        owner
            .publish_entries(
                slots.into(),
                crate::bind::concepts::classification::types::PreparedAttempts(Vec::new()),
                &build
            )
            .0,
        expected
    );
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
        self.entry.binding == *binding
            && self.entry.rule == *rule
            && matches!(self.tail_split, PublishedReads::GateOnly)
    }
}
