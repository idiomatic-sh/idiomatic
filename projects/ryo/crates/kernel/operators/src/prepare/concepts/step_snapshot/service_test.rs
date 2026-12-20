//! Unit proofs for [`super::service`] pool deduplication and glob boundary validation.
use super::interface::StepSnapshotServicePort;
use super::types::{PoolEncoder, RestoredPools};
use crate::compare::concepts::glob_pattern::types::{AuthoredGlob, GlobIndex, OwnedGlobText};
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::prepare::types::{
    BoundNode, BoundSource, Consumers, Gate, NodeProfile, Producer, RowFailure, StepScope,
    StepSummary, StopDeps, StopFlags, SubjectScope,
};
use crate::run::service_test::Calls;
use crate::snapshot::schema::{GlobPoolId, RegexPoolId};
use crate::snapshot::types::BoundNodeSnapshots;
use crate::snapshot::types::{
    BoundNodeSnapshot, CallPoolId, ConsumersSnapshot, FaultRiskSnapshot, FileDomainSnapshot,
    GlobByteOffset, GlobPoolEntry, InterpretedGlobSnapshot, MultiplicityBlindnessSnapshot,
    NodeProfileSnapshot, OptionalNodeFault, OptionalPreparedStep, PatternString,
    PreparedRestoreFault, ProbeReachabilitySnapshot, ProducerSnapshot, RelationDepsMask,
    RelationOverflowSnapshot, ScanSelectivitySnapshot, ShapePoolId, StopDepsSnapshot,
    StopFlagsBits, SubgraphWeightValue, TraversalCostSnapshot,
};
use crate::steps::types::RelationInput;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};

/// One base relation with no upstream dependencies.
fn base_node(shape: &Shape) -> BoundNode {
    BoundNode {
        call: OperatorCall::Base(RelationInput::from(0_u32)),
        shape: shape.clone(),
        inputs: Vec::new(),
        sources: Vec::new(),
        scope: SubjectScope::AllRows,
        summary: StepSummary {
            gate: Gate::Always,
            fails: RowFailure::Never,
            columns: Box::new([]),
            tests: Box::new([]),
        },
        consumers: Consumers::Unused,
        consumer_count: Count::from(0_usize),
        producers: Vec::new(),
        source_shapes: Vec::new(),
        binding: None,
        fault: None,
        lifetime: StepScope::PerFile,
        profile: NodeProfile::default(),
        stop_flags: StopFlags(0_u8),
        stop_deps: StopDeps::None,
    }
}

/// The wire representation of a base relation in the first pool slot.
fn stored_node() -> BoundNodeSnapshot {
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
        step_binding: OptionalPreparedStep::Absent,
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

/// A compiled suffix and an interpreted pattern with a required directory.
fn glob_entry() -> GlobPoolEntry {
    GlobPoolEntry {
        compiled_patterns: vec![PatternString("^.*\\.rs$".to_owned())],
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("src/a*.rs".to_owned()),
            required_start: GlobByteOffset(0_u32),
            required_end: GlobByteOffset(4_u32),
        }],
    }
}

/// Two independent shapes let restoration distinguish reversed pool indices.
fn restored_pools(first: Shape, second: Shape) -> RestoredPools {
    RestoredPools {
        shapes: vec![first, second],
        regexes: Vec::new(),
        globs: Vec::new(),
        calls: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        symbol_sets: Vec::new(),
        node_count: Count::from(2_usize),
    }
}

#[test]
fn pool_encoder_deduplicates_shapes_and_regexes_and_validates_glob_bounds() {
    check(&super::factory::new(Off));
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    // Encode one node and then a pair. Restore the pair with a full and a truncated pool.
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::prepare::concepts::step_snapshot::service::snapshot_nodes",
            2
        )
    );
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::prepare::concepts::step_snapshot::service::restore_nodes",
            2
        )
    );
}

/// Validate shared references against explicit pool positions and malformed entries.
fn check(service: &impl StepSnapshotServicePort) {
    let mut pools = PoolEncoder::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Node,
    }]);
    let node = || base_node(&shape);
    assert_eq!(
        service.snapshot_nodes(&[node()], &mut pools).0,
        [stored_node()]
    );
    assert_eq!(
        service.snapshot_nodes(&[node(), node()], &mut pools).0,
        [stored_node(), stored_node()]
    );
    let mut second = stored_node();
    second.shape_id = ShapePoolId(1);
    let snapshots = BoundNodeSnapshots(vec![second, stored_node()]);
    assert_eq!(pools.shapes.len(), 1_usize);

    let word = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("name".to_owned()),
        kind: CellKind::Symbol,
    }]);
    let mut restored = restored_pools(shape.clone(), word.clone());
    assert_eq!(
        service
            .restore_nodes(snapshots.clone(), &restored)
            .map(|nodes| nodes
                .0
                .into_iter()
                .map(|step| step.shape)
                .collect::<Vec<_>>()),
        Ok(vec![word, shape])
    );
    restored.shapes.truncate(1);
    assert_eq!(
        service
            .restore_nodes(snapshots, &restored)
            .map(|nodes| nodes
                .0
                .into_iter()
                .map(|step| step.shape)
                .collect::<Vec<_>>()),
        Err(PreparedRestoreFault::InvalidPoolIndex)
    );

    let r0 = service.intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    let r1 = service.intern_regex(&mut pools, PatternString("^abc$".to_owned()));
    assert_eq!(r0, r1);
    assert_eq!(pools.regexes.len(), 1_usize);

    assert_eq!(
        service.intern_regex(&mut pools, PatternString("^def$".to_owned())),
        RegexPoolId(1)
    );
    assert_eq!(
        service
            .compile_regex(&PatternString("^abc$".to_owned()))
            .map(|regex| [regex.is_match(b"abc"), regex.is_match(b"xabc")]),
        Ok([true, false])
    );
    assert_eq!(
        service
            .compile_regex(&PatternString("[".to_owned()))
            .map(|regex| [regex.is_match(b"abc"), regex.is_match(b"xabc")]),
        Err(PreparedRestoreFault::InvalidPatternCompilation)
    );

    let entry = glob_entry();
    let text = OwnedGlobText {
        pattern: AuthoredGlob("src/a*.rs".into()),
        required: GlobIndex(0)..GlobIndex(4),
    };
    assert_eq!(
        service
            .compile_glob_entry(entry.clone())
            .map(|program| program.interpreted),
        Ok(std::sync::Arc::from([text]))
    );
    let valid = service.compile_glob_entry(entry.clone());
    let compiled = valid.expect("valid glob compiles");
    assert_eq!(compiled.interpreted.len(), 1_usize);
    assert!(compiled.compiled.is_match(b"lib.rs"));
    assert!(!compiled.compiled.is_match(b"lib.rs.txt"));

    assert_eq!(service.intern_glob(&mut pools, &compiled), GlobPoolId(0));
    assert_eq!(service.intern_glob(&mut pools, &compiled), GlobPoolId(0));
    assert_eq!(pools.globs, [entry]);

    let bad = GlobPoolEntry {
        compiled_patterns: Vec::new(),
        interpreted: vec![InterpretedGlobSnapshot {
            glob_pattern: PatternString("αβ".to_owned()),
            required_start: GlobByteOffset(1_u32),
            required_end: GlobByteOffset(2_u32),
        }],
    };
    assert_eq!(
        service
            .compile_glob_entry(bad)
            .map(|program| program.interpreted),
        Err(PreparedRestoreFault::InvalidGlobBounds)
    );
}

#[test]
fn byte_regex_matches_invalid_utf8_only_with_the_complete_suffix() {
    check_binary(&super::factory::new(Off));
    check_binary(&super::factory::new(Recorder::default()));
}

fn check_binary(service: &impl StepSnapshotServicePort) {
    let binary = PatternString(r"(?-u:\A\xFF[0-9]{2}\z)".to_owned());
    assert_eq!(
        service.compile_regex(&binary).map(|regex| [
            regex.is_match(b"\xff42"),
            regex.is_match(b"\xff4"),
            regex.is_match(b"\xff4x"),
            regex.is_match(b"x\xff42"),
            regex.is_match(b"\xff42\n"),
        ]),
        Ok([true, false, false, false, false])
    );
}

#[test]
fn restored_projection_requires_a_strictly_earlier_producer() {
    check_projection(&super::factory::new(Off));
    let kit = Recorder::default();
    check_projection(&super::factory::new(kit.clone()));
    // The selected recorder sees both the valid predecessor and the refused self-edge.
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::prepare::concepts::step_snapshot::service::restore_nodes",
            2
        )
    );
}

fn check_projection(service: &impl StepSnapshotServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let mut pools = restored_pools(shape.clone(), Shape::from(Vec::new()));
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["id".to_owned().into()],
    });
    pools.calls.push(project.clone());
    let mut input = stored_node();
    input.consumer_class = ConsumersSnapshot::Single;
    input.consumers_total = 1_usize.into();
    let projection = |source| BoundNodeSnapshot {
        call_id: CallPoolId(1),
        node_inputs: vec![source],
        node_sources: vec![BoundSource::Node(source)],
        node_producers: vec![ProducerSnapshot::Node(source)],
        input_shapes: vec![ShapePoolId(0)],
        ..stored_node()
    };
    let nodes = service
        .restore_nodes(
            BoundNodeSnapshots(vec![input.clone(), projection(0.into())]),
            &pools,
        )
        .expect("the second node reads the first");
    let [base, child] = nodes.0.as_slice() else {
        panic!("the base and projection retain their ordinals");
    };
    assert_eq!(base.call, OperatorCall::Base(0.into()));
    assert_eq!(child.call, project);
    assert_eq!(child.inputs, [0.into()]);
    assert_eq!(child.sources, [BoundSource::Node(0.into())]);
    assert_eq!(child.source_shapes, [shape]);
    assert!(matches!(child.producers.as_slice(), [Producer::Node(id)] if *id == 0.into()));

    // All three references agree and the id is in range, but a self-edge is invalid.
    assert_eq!(
        service
            .restore_nodes(
                BoundNodeSnapshots(vec![input, projection(1.into())]),
                &pools
            )
            .unwrap_err(),
        PreparedRestoreFault::InvalidNodeIndex
    );
}

#[test]
fn snapshot_nodes_keeps_an_empty_program_free_of_pool_entries() {
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
    let mut pools = PoolEncoder::default();
    assert_eq!(owner.snapshot_nodes(&[], &mut pools).0.len(), 0);
    assert_eq!(pools.calls.len(), 0);
    assert_eq!(pools.shapes.len(), 0);
    let recorded = kit.snapshot().unwrap();
    let points = &recorded.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::prepare::concepts::step_snapshot::service::snapshot_nodes"].calls,
        1
    );
}
