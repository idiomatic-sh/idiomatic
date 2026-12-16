//! Round-trip parity and fail-closed validation tests for [`PreparedSnapshot`].
use super::interface::SnapshotServicePort;
use super::types::{
    BoundNodeSnapshot, BoundOperationSnapshot, BoundPredicateSnapshot, CallPoolId,
    CandidatesSnapshot, ConsumersSnapshot, EmissionModeSnapshot, FaultRiskSnapshot,
    FileDomainSnapshot, FloatBitPattern, GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot,
    MultiplicityBlindnessSnapshot, MultiplicitySnapshot, NodeProfileSnapshot, OptionalAdmission,
    OptionalFloatBits, OptionalNodeFault, OptionalPreparedStep, PartitionSubgraphSnapshot,
    PatternString, PreparedRestoreFault, PreparedSnapshot, PreparedStepSnapshot,
    ProbeReachabilitySnapshot, ProducerSnapshot, RecipeScopeSnapshot, RelationDepsMask,
    RelationOverflowSnapshot, RuleDemandSnapshot, ScalarSnapshot, ScanSelectivitySnapshot,
    SelectionSnapshot, ShapePoolId, StopDepsSnapshot, StopFlagsBits, SubgraphWeightValue,
    TraversalCostSnapshot,
};
use crate::compare::service_test::Calls;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, Function, FunctionCall, LiteralText,
    PlanConstant, PlanExpression, RowComparison, SourceAlias,
};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::types::{OperatorCall, OperatorName, SelectArguments};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, step_snapshot};
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{
    BoundSource, EmissionMode, Gate, LogicalNode, PlanInput, PlanInputList, PreparedProgram,
    RowFailure, RuleOrdinal, StepScope, StepSummary, SubjectScope, TreeForm, TreeInput,
};
use crate::snapshot::schema::{
    AnchorPlanSnapshot, BranchWeight, BytePredicateSnapshot, ChildCountIndex,
    ChildCountSpecSnapshot, ChildOrdinalGuardSnapshot, FieldConditionSnapshot, GlobPoolId,
    HopOpSnapshot, MatcherIndex, MatcherPlanSnapshot, NodeCheckFlags, NodeCheckSnapshot,
    OptionalEdges, OptionalNodeBinding, OptionalSeed, OrdinalValue, PatternDemandSnapshot,
    PatternGuardSnapshot, PatternRegIndex, PredicateIndex, PrefixAtomSnapshot,
    PrefixConditionSnapshot, PrefixDedupSnapshot, PrefixFingerprintValue, PrefixMatcherSnapshot,
    PrefixMaterializeModeSnapshot, PrefixNodeBindingSnapshot, PrefixOutColSnapshot,
    PrefixPhysicalColSnapshot, PrefixTextIndex, RegexPoolId, SignedCount, SnapshotBytes,
    SnapshotWord, SyntaxPrefixSnapshot, TreePatternSnapshot, UnionBranchSnapshot,
};
use crate::steps::types::{PlanNodeId, RelationInput, StepNumber};
use crate::worker::interface::WorkerServicePort as _;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextCount};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort as _;

/// Build a canonical `Elements` schema for syntax prefix tests.
fn elements_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from("kind".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("text".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ])
}

/// Build an unconstrained [`NodeCheckSnapshot`] with optional required kind words.
fn node_check(kinds: Vec<SnapshotWord>) -> NodeCheckSnapshot {
    NodeCheckSnapshot {
        kinds,
        cond: PrefixConditionSnapshot::Always,
        field_cond: FieldConditionSnapshot::Negative {
            words: Vec::new(),
            matches_empty: Presence::Present,
        },
        flags: NodeCheckFlags {
            must_have_parent: Presence::Absent,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
        },
        seed_matcher: OptionalSeed::Absent,
    }
}

/// Builds the `Select` filter call matching `kind = "fn_item"` and `matches(text, "^foo_[0-9]+$")`.
fn sample_filter_call() -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(0_usize),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::And(ExpressionPair {
                left: Box::new(PlanExpression::Compare(RowComparison {
                    comparator: Comparator::Equal,
                    left: Box::new(PlanExpression::Column(ExpressionColumn {
                        column: ColumnName::from("kind".to_owned()),
                        alias: SourceAlias::Unwritten,
                    })),
                    right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                        LiteralText::from("fn_item".to_owned()),
                    ))),
                })),
                right: Box::new(PlanExpression::Call(FunctionCall {
                    function: Function::Matches,
                    arguments: vec![
                        PlanExpression::Column(ExpressionColumn {
                            column: ColumnName::from("text".to_owned()),
                            alias: SourceAlias::Unwritten,
                        }),
                        PlanExpression::Literal(PlanConstant::Text(LiteralText::from(
                            "^foo_[0-9]+$".to_owned(),
                        ))),
                    ],
                })),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

#[test]
fn prepared_program_round_trips_pools_and_select_recipes() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let prepare = crate::builder::planner(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(ryo_symbols::factory::new(Off), Off),
        Off,
    );
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let fn_kind = fixture_words.intern(&mut dict, b"fn_item".as_slice().into());
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let filter_call = sample_filter_call();

    let tree_cols = [
        ColumnNumber::from(0_u32),
        ColumnNumber::from(1_u32),
        ColumnNumber::from(2_u32),
        ColumnNumber::from(3_u32),
        ColumnNumber::from(4_u32),
    ];
    let base_inputs = [PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &tree_cols,
    })];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, base_inputs[0], elements_shape());
    let base_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_inputs),
            scope: StepScope::PerFile,
        },
    );
    let sel_inputs = [PlanInput::Node(base_id)];
    let sel_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &filter_call,
            inputs: PlanInputList(&sel_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(
        &mut logical,
        RuleOrdinal::from(0_u32),
        sel_id,
        ColumnNumber::from(0_u32),
    );

    let kind_words = [CellWord::from(u64::from(u32::from(fn_kind)))];
    let prepared = prepare
        .prepare(&logical, &kind_words, &mut dict)
        .expect("prepare succeeds");
    let kit = Recorder::default();
    let initial_words = TextCount::from(&dict);
    let snapshots = plan_snapshots(kit.clone());
    let snap = snapshots.snapshot_prepared(&prepared);
    assert_eq!(snap.regexes.len(), 1_usize, "regex deduplicated in pool");
    let restored = snapshots
        .restore_prepared(snap.clone())
        .expect("restore succeeds");
    let resnap = snapshots.snapshot_prepared(&restored);
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::snapshot::service::snapshot_prepared"].calls,
        2
    );

    assert_eq!(resnap.nodes.len(), snap.nodes.len());
    assert_eq!(resnap.regexes, snap.regexes);
    assert_eq!(resnap.globs, snap.globs);
    assert_eq!(resnap.calls, snap.calls);
    assert_eq!(resnap.symbol_sets, snap.symbol_sets);
    assert_eq!(resnap.prefix, snap.prefix);
    assert_eq!(
        restored.as_ref().prefix.kind_offsets.as_ref(),
        prepared.as_ref().prefix.kind_offsets.as_ref()
    );
    assert_eq!(
        restored.as_ref().prefix.kind_entries.as_ref(),
        prepared.as_ref().prefix.kind_entries.as_ref()
    );
    assert_eq!(TextCount::from(&dict), initial_words);
}

/// Builds a 6-register Wave D3 `TreePattern` matcher with `ChildCountSpec`, `ChildCountLit`, and `seed`.
fn sample_six_reg_tree_pattern() -> PrefixMatcherSnapshot {
    let mut reg_nodes = (0_u64..6_u64)
        .map(|kind_ord| node_check(vec![SnapshotWord(kind_ord + 1_u64)]))
        .collect::<Vec<_>>();
    reg_nodes[0].seed_matcher = OptionalSeed::Matcher(MatcherIndex(0_u32));
    PrefixMatcherSnapshot {
        tree_relation: RelationInput::from(0_u32),
        edges_input: OptionalEdges::Relation(RelationInput::from(1_u32)),
        matcher_plan: MatcherPlanSnapshot::TreePattern(Box::new(TreePatternSnapshot {
            reg_nodes,
            axis_specs: Vec::new(),
            pattern_guards: vec![
                PatternGuardSnapshot::RegNe(PatternRegIndex(0_u8), PatternRegIndex(5_u8)),
                PatternGuardSnapshot::ChildCountLit(
                    PatternRegIndex(0_u8),
                    ChildCountIndex(0_u8),
                    Comparator::GreaterOrEqual,
                    SignedCount(2_i64),
                ),
            ],
            witness_checks: Vec::new(),
            count_specs: vec![ChildCountSpecSnapshot {
                child_check: node_check(vec![SnapshotWord(20_u64)]),
                child_ordinals: vec![ChildOrdinalGuardSnapshot {
                    op: Comparator::Less,
                    ordinal: OrdinalValue(5_u32),
                }],
            }],
            anchor_plans: vec![AnchorPlanSnapshot {
                anchor_reg: PatternRegIndex(0_u8),
                hop_ops: vec![
                    HopOpSnapshot::ToChild {
                        from: PatternRegIndex(0_u8),
                        target: PatternRegIndex(1_u8),
                    },
                    HopOpSnapshot::ToChild {
                        from: PatternRegIndex(1_u8),
                        target: PatternRegIndex(2_u8),
                    },
                    HopOpSnapshot::ToChild {
                        from: PatternRegIndex(2_u8),
                        target: PatternRegIndex(3_u8),
                    },
                    HopOpSnapshot::ToChild {
                        from: PatternRegIndex(3_u8),
                        target: PatternRegIndex(4_u8),
                    },
                    HopOpSnapshot::ToChild {
                        from: PatternRegIndex(4_u8),
                        target: PatternRegIndex(5_u8),
                    },
                ],
                weight: BranchWeight(3_u8),
            }],
            emitted_regs: vec![PatternRegIndex(0_u8), PatternRegIndex(5_u8)],
            demands: PatternDemandSnapshot {
                upstream_text_kinds: vec![SnapshotWord(1_u64)],
                upstream_text_fields: Vec::new(),
                rhs_text_kinds: vec![SnapshotWord(2_u64)],
                rhs_text_fields: Vec::new(),
                upstream_all_spans: Presence::Absent,
                rhs_all_spans: Presence::Absent,
            },
        })),
    }
}

/// Stored plan using a multi-register tree and a union.
fn prefix_with_union() -> PreparedSnapshot {
    let base_snap = empty_snapshot();
    let mut snap = PreparedSnapshot {
        regexes: vec![PatternString("^test_.*$".to_owned())],
        globs: vec![GlobPoolEntry {
            compiled_patterns: vec![PatternString("^.*\\.rs$".to_owned())],
            interpreted: vec![InterpretedGlobSnapshot {
                glob_pattern: PatternString("src/[a-z]*.rs".to_owned()),
                required_start: GlobByteOffset(0_u32),
                required_end: GlobByteOffset(4_u32),
            }],
        }],
        ..base_snap
    };

    let single = PrefixMatcherSnapshot {
        tree_relation: RelationInput::from(0_u32),
        edges_input: OptionalEdges::Absent,
        matcher_plan: MatcherPlanSnapshot::SingleNode {
            required_kinds: vec![SnapshotWord(10_u64)],
            condition: PrefixConditionSnapshot::All(vec![
                PrefixAtomSnapshot::Text(PredicateIndex(0_u32)),
                PrefixAtomSnapshot::Text(PredicateIndex(1_u32)),
            ]),
            reads_base_text: Presence::Present,
            needs_text: Presence::Present,
            needs_span: Presence::Absent,
        },
    };
    let tree_pat = sample_six_reg_tree_pattern();
    let union_matcher = PrefixMatcherSnapshot {
        tree_relation: RelationInput::from(0_u32),
        edges_input: OptionalEdges::Absent,
        matcher_plan: MatcherPlanSnapshot::Union(vec![
            UnionBranchSnapshot {
                branch_matcher: MatcherIndex(0_u32),
                branch_output: vec![
                    PrefixOutColSnapshot::Tree(
                        PatternRegIndex(0_u8),
                        PrefixPhysicalColSnapshot::Id,
                    ),
                    PrefixOutColSnapshot::ConstText(PrefixTextIndex(0_u32)),
                ],
                branch_dedup: PrefixDedupSnapshot::None,
            },
            UnionBranchSnapshot {
                branch_matcher: MatcherIndex(1_u32),
                branch_output: vec![
                    PrefixOutColSnapshot::Tree(
                        PatternRegIndex(1_u8),
                        PrefixPhysicalColSnapshot::Id,
                    ),
                    PrefixOutColSnapshot::ChildCount(PatternRegIndex(0_u8), ChildCountIndex(0_u8)),
                ],
                branch_dedup: PrefixDedupSnapshot::Distinct,
            },
        ]),
    };

    snap.prefix = SyntaxPrefixSnapshot {
        prefix_fingerprint: PrefixFingerprintValue(0xDEAD_BEEF_CAFE_BABE_u64),
        kind_words: vec![
            SnapshotWord(1_u64),
            SnapshotWord(2_u64),
            SnapshotWord(10_u64),
            SnapshotWord(20_u64),
        ],
        byte_predicates: vec![
            BytePredicateSnapshot::Regex(RegexPoolId(0_u32)),
            BytePredicateSnapshot::Glob(GlobPoolId(0_u32)),
        ],
        const_texts: vec![SnapshotBytes(b"const_label".to_vec())],
        matchers: vec![single, tree_pat, union_matcher],
        node_bindings: Vec::new(),
        node_matchers: Vec::new(),
    };

    snap
}
#[test]
fn wave_d3_prefix_with_six_regs_child_count_const_text_and_union_round_trips() {
    let mut snap = prefix_with_union();
    let step_kit = Recorder::default();
    let pattern_kit = Recorder::default();
    let prefix_kit = Recorder::default();
    let steps = step_snapshot::factory::new(step_kit.clone());
    let patterns = prefix_pattern_snapshot::factory::new(pattern_kit.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, prefix_kit.clone());
    let selected = super::factory::new(steps, prefixes, Off);
    let restored = selected
        .restore_prepared(snap.clone())
        .expect("wave d3 prefix restores cleanly");
    assert!(
        !restored.as_ref().prefix.kind_offsets.is_empty(),
        "CSR kind_offsets rebuilt from kind_words_snapshot"
    );
    assert!(
        !restored
            .as_ref()
            .prefix
            .pattern_dispatch
            .matcher_node_base
            .is_empty(),
        "PatternKindDispatch rebuilt from kind_words_snapshot"
    );
    assert_ne!(
        restored.as_ref().prefix.fingerprint.0,
        0xDEAD_BEEF_CAFE_BABE_u64,
        "restore_prefix recomputes fingerprint rather than trusting persisted value"
    );
    let round_tripped = selected.snapshot_prepared(&restored);
    snap.prefix.prefix_fingerprint = PrefixFingerprintValue(restored.as_ref().prefix.fingerprint.0);
    assert_eq!(round_tripped.prefix, snap.prefix);
    for (kit, encode, decode) in [
        (
            step_kit,
            "ryo_operators::prepare::concepts::step_snapshot::service::snapshot_nodes",
            "ryo_operators::prepare::concepts::step_snapshot::service::restore_nodes",
        ),
        (
            prefix_kit,
            "ryo_operators::prepare::concepts::prefix_snapshot::service::snapshot_prefix",
            "ryo_operators::prepare::concepts::prefix_snapshot::service::restore_prefix",
        ),
        (
            pattern_kit,
            "ryo_operators::prepare::concepts::prefix_pattern_snapshot::service::snap_tree_pattern",
            "ryo_operators::prepare::concepts::prefix_pattern_snapshot::service::restore_tree_pattern",
        ),
    ] {
        let recording = kit.snapshot().unwrap();
        let points = &recording.threads[&std::thread::current().id()].points;
        assert_eq!(points[encode].calls, 1);
        assert_eq!(points[decode].outcomes["Succeeded"], 1);
    }
}

/// Builds a single minimal bound node containing a `NaN` finite-number predicate.
fn nan_finite_bound_node() -> BoundNodeSnapshot {
    BoundNodeSnapshot {
        call_id: CallPoolId(0_u32),
        shape_id: ShapePoolId(0_u32),
        node_inputs: Vec::new(),
        node_sources: Vec::new(),
        subject_scope: SubjectScope::AllRows,
        step_summary: StepSummary {
            gate: Gate::Always,
            fails: RowFailure::Never,
            columns: Box::new([]),
            tests: Box::new([]),
        },
        consumer_class: ConsumersSnapshot::Unused,
        consumers_total: Count::from(0_usize),
        node_producers: Vec::new(),
        input_shapes: Vec::new(),
        step_binding: OptionalPreparedStep::Step(PreparedStepSnapshot {
            operator: OperatorName::Select,
            payload: BoundOperationSnapshot::Select(SelectionSnapshot {
                select_admission: OptionalAdmission::Absent,
                select_candidates: CandidatesSnapshot::All,
                select_values: Vec::new(),
                select_condition: ScalarSnapshot::Test(
                    BoundPredicateSnapshot::Finite(OptionalFloatBits::Bits(FloatBitPattern(
                        f64::NAN.to_bits(),
                    ))),
                    Box::new(ScalarSnapshot::Value(
                        CellKind::Number,
                        CellWord::from(0_u64),
                    )),
                ),
                select_multiplicity: MultiplicitySnapshot::All,
            }),
            recipe_scope: RecipeScopeSnapshot::Graph,
        }),
        node_fault: OptionalNodeFault::Absent,
        step_lifetime: StepScope::PerFile,
        node_profile: NodeProfileSnapshot {
            heavy_traversal: TraversalCostSnapshot::Light,
            subgraph_weight: SubgraphWeightValue(0_u16),
            unfiltered_scan: ScanSelectivitySnapshot::Selective,
            subgraph_may_fault: FaultRiskSnapshot::Clean,
            file_domain: FileDomainSnapshot::General,
            multiplicity_blind: MultiplicityBlindnessSnapshot::Observing,
            relation_deps_mask: RelationDepsMask(0_u64),
            relation_deps_overflow: RelationOverflowSnapshot::Bounded,
            probe_reachable: ProbeReachabilitySnapshot::None,
        },
        node_stop_flags: StopFlagsBits(0_u8),
        node_stop_deps: StopDepsSnapshot::None,
    }
}

#[test]
fn restore_prepared_rejects_corrupted_indices_patterns_and_cycles() {
    let recorder = Recorder::default();
    let selected = plan_snapshots(recorder.clone());
    let restore_point = "ryo_operators::snapshot::service::restore_prepared";
    let mut bad_regex_pool = empty_snapshot();
    bad_regex_pool.prefix.byte_predicates = vec![BytePredicateSnapshot::Regex(RegexPoolId(9_u32))];
    assert_eq!(
        selected.restore_prepared(bad_regex_pool).unwrap_err(),
        PreparedRestoreFault::InvalidPoolIndex
    );

    let recording = recorder.snapshot().unwrap();
    let points = &recording.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::prepare::concepts::prefix_snapshot::service::restore_prefix"]
            .outcomes["Failed"],
        1
    );
    assert_eq!(points[restore_point].outcomes["Failed"], 1);
    let mut bad_regex = empty_snapshot();
    bad_regex.regexes = vec![PatternString("[unclosed".to_owned())];
    assert_eq!(
        selected.restore_prepared(bad_regex).unwrap_err(),
        PreparedRestoreFault::InvalidPatternCompilation
    );

    let mut bad_glob = empty_snapshot();
    bad_glob.globs = vec![GlobPoolEntry {
        compiled_patterns: Vec::new(),
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("αβ".to_owned()),
            required_start: GlobByteOffset(1_u32),
            required_end: GlobByteOffset(2_u32),
        }],
    }];
    assert_eq!(
        selected.restore_prepared(bad_glob).unwrap_err(),
        PreparedRestoreFault::InvalidGlobBounds
    );

    let mut bad_finite = empty_snapshot();
    bad_finite.calls = vec![OperatorCall::Base(RelationInput::from(0_u32))];
    bad_finite.shapes = vec![Shape::from(Vec::new())];
    bad_finite.nodes = vec![nan_finite_bound_node()];
    assert_eq!(
        selected.restore_prepared(bad_finite).unwrap_err(),
        PreparedRestoreFault::InvalidFiniteNumber
    );

    let mut cyclic_union = empty_snapshot();
    cyclic_union.prefix.matchers = vec![PrefixMatcherSnapshot {
        tree_relation: RelationInput::from(0_u32),
        edges_input: OptionalEdges::Absent,
        matcher_plan: MatcherPlanSnapshot::Union(vec![UnionBranchSnapshot {
            branch_matcher: MatcherIndex(0_u32),
            branch_output: Vec::new(),
            branch_dedup: PrefixDedupSnapshot::None,
        }]),
    }];
    assert_eq!(
        selected.restore_prepared(cyclic_union).unwrap_err(),
        PreparedRestoreFault::InvalidPrefixIndex
    );

    let mut bad_const_text = empty_snapshot();
    bad_const_text.calls = vec![OperatorCall::Base(RelationInput::from(0_u32))];
    bad_const_text.shapes = vec![Shape::from(Vec::new())];
    bad_const_text.prefix.matchers = vec![PrefixMatcherSnapshot {
        tree_relation: RelationInput::from(0_u32),
        edges_input: OptionalEdges::Absent,
        matcher_plan: MatcherPlanSnapshot::SingleNode {
            required_kinds: vec![SnapshotWord(1_u64)],
            condition: PrefixConditionSnapshot::Always,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
        },
    }];
    bad_const_text.prefix.node_bindings =
        vec![OptionalNodeBinding::Bound(PrefixNodeBindingSnapshot {
            bound_matcher: MatcherIndex(0_u32),
            bound_output: vec![PrefixOutColSnapshot::ConstText(PrefixTextIndex(42_u32))],
            bound_dedup: PrefixDedupSnapshot::None,
            bound_mode: PrefixMaterializeModeSnapshot::Direct,
        })];
    assert_eq!(
        selected.restore_prepared(bad_const_text).unwrap_err(),
        PreparedRestoreFault::InvalidNodeCount
    );
    let recovered = selected
        .restore_prepared(empty_snapshot())
        .expect("failure must not poison subsequent restores");
    assert_eq!(recovered.as_ref().emission, EmissionMode::AdHoc);
    let totals = recorder.snapshot().unwrap();
    let outcomes = &totals.threads[&std::thread::current().id()].points[restore_point].outcomes;
    assert_eq!(outcomes["Failed"], 6);
    assert_eq!(outcomes["Succeeded"], 1);
}

#[test]
fn restore_prepared_rejects_cycles_arity_mismatches_and_duplicates() {
    let selected = plan_snapshots(Off);
    let mut self_cycle = empty_snapshot();
    self_cycle.calls = vec![OperatorCall::Base(RelationInput::from(0_u32))];
    self_cycle.shapes = vec![Shape::from(Vec::new())];
    let mut node = nan_finite_bound_node();
    node.step_binding = OptionalPreparedStep::Absent;
    node.node_inputs = vec![PlanNodeId::from(0_u32)];
    node.node_sources = vec![BoundSource::Node(PlanNodeId::from(0_u32))];
    node.node_producers = vec![ProducerSnapshot::Node(PlanNodeId::from(0_u32))];
    node.input_shapes = vec![ShapePoolId(0_u32)];
    self_cycle.nodes = vec![node];
    assert_eq!(
        selected.restore_prepared(self_cycle).unwrap_err(),
        PreparedRestoreFault::InvalidNodeIndex
    );

    let mut bad_arity = empty_snapshot();
    bad_arity.calls = vec![OperatorCall::Base(RelationInput::from(0_u32))];
    bad_arity.shapes = vec![Shape::from(Vec::new())];
    let mut arity_node = nan_finite_bound_node();
    arity_node.step_binding = OptionalPreparedStep::Absent;
    arity_node.node_sources = vec![BoundSource::Catalog {
        relation: Relation::SyntaxTree,
        slot: Count::from(0_usize),
    }];
    arity_node.node_producers = Vec::new();
    bad_arity.nodes = vec![arity_node];
    assert_eq!(
        selected.restore_prepared(bad_arity).unwrap_err(),
        PreparedRestoreFault::InvalidNodeIndex
    );

    let mut dup_demands = empty_snapshot();
    dup_demands.rule_demands = vec![
        RuleDemandSnapshot {
            rule: RuleOrdinal::from(1_u32),
            demands: Vec::new(),
        },
        RuleDemandSnapshot {
            rule: RuleOrdinal::from(1_u32),
            demands: Vec::new(),
        },
    ];
    assert_eq!(
        selected.restore_prepared(dup_demands).unwrap_err(),
        PreparedRestoreFault::DuplicateRuleDemand
    );
}

/// A select with a real input boundary, followed by isolated corruptions of that boundary.
#[test]
fn partition_restore_checks_both_shapes_and_requires_an_entry_source() {
    let selected = plan_snapshots(Off);
    let mut snapshot = empty_snapshot();
    snapshot.shapes = vec![elements_shape()];
    snapshot.calls = vec![sample_filter_call()];
    let mut node = nan_finite_bound_node();
    node.step_binding = OptionalPreparedStep::Absent;
    node.node_sources = vec![BoundSource::Catalog {
        relation: Relation::SyntaxTree,
        slot: Count::from(0_usize),
    }];
    node.node_producers = vec![ProducerSnapshot::Relation(RelationInput::from(0_u32))];
    node.input_shapes = vec![ShapePoolId(0_u32)];
    snapshot.nodes.push(node);
    let partition = PartitionSubgraphSnapshot {
        target_node: 0_u32.into(),
        target_column: 0_u32.into(),
        entry_id: 0_u32.into(),
        keyed_source: 0_usize.into(),
        keyed_col: 0_u32.into(),
        subgraph_nodes: vec![0_u32.into()],
        external_nodes: Vec::new(),
    };
    snapshot.partition_subgraphs.push(partition.clone());
    let valid = selected
        .restore_prepared(snapshot.clone())
        .expect("valid partition");
    assert_eq!(
        selected.snapshot_prepared(&valid).partition_subgraphs,
        snapshot.partition_subgraphs
    );
    for bad in [
        PartitionSubgraphSnapshot {
            target_column: u32::MAX.into(),
            ..partition.clone()
        },
        PartitionSubgraphSnapshot {
            keyed_col: u32::MAX.into(),
            ..partition.clone()
        },
        PartitionSubgraphSnapshot {
            keyed_source: 1_usize.into(),
            ..partition.clone()
        },
    ] {
        let mut corrupt = snapshot.clone();
        corrupt.partition_subgraphs = vec![bad];
        assert_eq!(
            selected.restore_prepared(corrupt).unwrap_err(),
            PreparedRestoreFault::InvalidPartitionKey
        );
    }
    let mut duplicate = snapshot.clone();
    duplicate.partition_subgraphs.push(partition);
    assert_eq!(
        selected.restore_prepared(duplicate).unwrap_err(),
        PreparedRestoreFault::DuplicatePartitionTarget
    );
    let entry = snapshot.nodes.first_mut().expect("entry");
    entry.node_sources.clear();
    entry.node_producers.clear();
    entry.input_shapes.clear();
    assert_eq!(
        selected.restore_prepared(snapshot).unwrap_err(),
        PreparedRestoreFault::InvalidPartitionKey
    );
}

/// A serialized graph with no nodes or program-wide demands.
fn empty_snapshot() -> PreparedSnapshot {
    PreparedSnapshot {
        shapes: Vec::new(),
        regexes: Vec::new(),
        globs: Vec::new(),
        calls: Vec::new(),
        symbol_sets: Vec::new(),
        nodes: Vec::new(),
        demands: Vec::new(),
        rule_demands: Vec::new(),
        refused: Vec::new(),
        emission: EmissionModeSnapshot::AdHoc,
        partition_subgraphs: Vec::new(),
        prefix: SyntaxPrefixSnapshot {
            prefix_fingerprint: PrefixFingerprintValue(0),
            kind_words: Vec::new(),
            byte_predicates: Vec::new(),
            const_texts: Vec::new(),
            matchers: Vec::new(),
            node_bindings: Vec::new(),
            node_matchers: Vec::new(),
        },
    }
}

#[test]
fn emissions_are_independent_of_graph_size() {
    let steps = step_snapshot::factory::new(Off);
    let prefixes = prefix_snapshot::factory::new(
        steps.clone(),
        prefix_pattern_snapshot::factory::new(Off),
        Off,
    );
    check(&super::factory::new(steps, prefixes, Off));
    let kit = Recorder::default();
    check(&plan_snapshots(kit.clone()));
    assert_eq!(
        kit,
        Calls("ryo_operators::snapshot::service::snapshot_prepared", 1)
    );
    assert_eq!(
        kit,
        Calls("ryo_operators::snapshot::service::restore_prepared", 2)
    );
}

/// Check both wire modes and reject an invalid pool even in a graph without nodes.
fn check(service: &impl SnapshotServicePort) {
    assert_eq!(
        service
            .snapshot_prepared(&PreparedProgram::default())
            .emission,
        EmissionModeSnapshot::AdHoc
    );
    let mut declared = empty_snapshot();
    declared.emission = EmissionModeSnapshot::Declared;
    assert_eq!(
        service
            .restore_prepared(declared.clone())
            .map(|program| EmissionMode::from(&program)),
        Ok(EmissionMode::Declared)
    );
    declared.regexes.push(PatternString("[".to_owned()));
    assert_eq!(
        service
            .restore_prepared(declared)
            .map(|program| EmissionMode::from(&program)),
        Err(PreparedRestoreFault::InvalidPatternCompilation)
    );
}

/// Use the same worker configuration for the graph and both codec directions.
fn plan_snapshots(kit: impl Instruments) -> impl SnapshotServicePort + Clone + Send + Sync {
    let tables = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    crate::builder::worker(kit, trees.lookup().clone()).snapshots()
}
