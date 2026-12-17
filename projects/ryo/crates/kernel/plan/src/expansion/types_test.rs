//! Unit tests for [`super::types::Steps`] and [`super::types::SharedSteps`].
use crate::expansion::concepts::state::{
    factory, interface::StateServicePort as _, types::StepRemap,
};
use crate::expansion::types::BaseUses;
use crate::expansion::types::Emitted;
use crate::expansion::types::Readers;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::StepReplacement;
use crate::expansion::types::{SharedSteps, Steps, StepsInner};
use instrumentation::Off;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::UnionArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RelationLookup;
use ryo_table::table::schema::Shape;
use ryo_tree::tree_read::types::Presence;
use std::collections::HashMap;

/// Construct an empty [`Steps`] container for unit tests.
fn empty_steps() -> Steps {
    Steps::from(StepsInner {
        calls: Vec::new(),
        readers: Vec::new(),
        inputs: Vec::new(),
        shapes: Vec::new(),
        emitted: Vec::new(),
        emits: HashMap::new(),
        bases: Vec::new(),
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory: RelationLookup::NotARelation,
    })
}

#[test]
fn steps_round_trips_inner_and_exposes_fallbacks() {
    let mut steps = empty_steps();
    let base_zero = OperatorCall::Base(RelationInput::from(0_u32));
    let base_one = OperatorCall::Base(RelationInput::from(1_u32));
    let union = OperatorCall::Union(UnionArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(1_usize),
        extra: Vec::new(),
    });

    {
        let inner = steps.as_mut();
        inner.calls.push(base_zero);
        inner.calls.push(base_one);
        inner.calls.push(union);
        inner.inputs.push(Vec::new());
        inner.inputs.push(Vec::new());
        inner
            .inputs
            .push(vec![StepNumber::from(0_usize), StepNumber::from(1_usize)]);
        inner.readers.push(vec![StepNumber::from(2_usize)]);
        inner.readers.push(vec![StepNumber::from(2_usize)]);
        inner.readers.push(Vec::new());
        inner.shapes.push(Shape::from(Vec::new()));
        inner.shapes.push(Shape::from(Vec::new()));
        inner.shapes.push(Shape::from(Vec::new()));
        inner.emitted.push(Presence::Absent);
        inner.emitted.push(Presence::Absent);
        inner.emitted.push(Presence::Present);
        inner.bases.push(Vec::new());
        inner.bases.push(Vec::new());
        inner.bases.push(Vec::new());
    }

    assert_eq!(steps[..].len(), 3, "three steps should be recorded");
    assert_eq!(
        &steps[Readers(StepNumber::from(0_usize))],
        &[StepNumber::from(2_usize)],
        "step 0 should be read by step 2"
    );
    assert_eq!(
        steps[Emitted(StepNumber::from(2_usize))],
        Presence::Present,
        "step 2 should be marked emitted"
    );
    assert_eq!(
        steps[Emitted(StepNumber::from(99_usize))],
        Presence::Absent,
        "out-of-range step should default to absent emit"
    );
    assert!(
        steps[BaseUses(StepNumber::from(99_usize))].is_empty(),
        "out-of-range step should return empty base slice"
    );
    assert!(
        steps[StepNumber::from(99_usize)].as_ref().is_empty(),
        "out-of-range step should fall back to empty shape"
    );
    assert!(
        matches!(&steps[RuleOrdinal::from(0_u32)], RuleEmit::Unwritten),
        "unrecorded rule ordinal should fall back to unwritten emit"
    );

    let rewritten = OperatorCall::Union(UnionArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(0_usize),
        extra: Vec::new(),
    });
    steps.extend([StepReplacement {
        step: StepNumber::from(2_usize),
        call: rewritten,
        inputs: StepInputs(vec![StepNumber::from(0_usize), StepNumber::from(0_usize)]),
    }]);
    assert!(
        steps[Readers(StepNumber::from(1_usize))].is_empty(),
        "replaced step should detach old input reader edge"
    );
    assert_eq!(
        &steps[Readers(StepNumber::from(0_usize))],
        &[StepNumber::from(2_usize)],
        "replaced step should keep deduplicated new input reader edge"
    );

    let unwrapped = StepsInner::from(steps);
    assert_eq!(
        unwrapped.calls.len(),
        3,
        "into_inner should preserve step count"
    );
}

#[test]
fn shared_steps_hash_cons_and_remap_inputs() {
    let state = factory::new(Off);
    let mut shared = SharedSteps::default();
    let first = state.intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(0_u32)));
    let duplicate =
        state.intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(0_u32)));
    let second = state.intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(1_u32)));
    assert_eq!(
        first, duplicate,
        "identical calls should hash-cons to the same step"
    );
    assert_ne!(
        first, second,
        "distinct calls should receive distinct step ordinals"
    );

    let raw_union = OperatorCall::Union(UnionArguments {
        left: StepNumber::from(10_usize),
        right: StepNumber::from(11_usize),
        extra: Vec::new(),
    });
    let mut ordinals = [second; 12];
    ordinals[10] = first;
    let mapping = StepRemap::Compact(&ordinals);
    let remapped = state.remap_call(&raw_union, mapping);
    let merged_one = state.append_shared(&mut shared, &raw_union, &ordinals);
    let merged_two = state.intern_shared(&mut shared, remapped);
    assert_eq!(
        merged_one, merged_two,
        "append_shared should match remap_call + intern_shared"
    );
    assert_eq!(
        shared.steps.len(),
        3,
        "hash-consing should retain three distinct steps"
    );
}

fn union_with_unmapped_input() -> OperatorCall {
    OperatorCall::Union(UnionArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(1_usize),
        extra: Vec::new(),
    })
}

#[test]
#[should_panic(expected = "missing ordinal for step input")]
fn compact_remap_rejects_missing_inputs_before_interning() {
    let mut shared = SharedSteps::default();
    let state = factory::new(Off);
    let first = state.intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(0_u32)));
    let _ordinal = state.append_shared(&mut shared, &union_with_unmapped_input(), &[first]);
}

#[test]
#[should_panic(expected = "missing ordinal for step input")]
fn compact_remap_rejects_an_unassigned_slot_inside_the_map() {
    let state = factory::new(Off);
    let mut shared = SharedSteps::default();
    let first = state.intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(0_u32)));
    let mapping = [first, StepNumber::from(usize::MAX)];
    let _ordinal = state.append_shared(&mut shared, &union_with_unmapped_input(), &mapping);
}

#[test]
#[should_panic(expected = "missing ordinal for step input")]
fn rebuilt_remap_rejects_an_unassigned_slot_inside_the_map() {
    let mapping = [StepNumber::from(0_usize), StepNumber::from(usize::MAX)];
    let _call =
        factory::new(Off).remap_call(&union_with_unmapped_input(), StepRemap::Rebuilt(&mapping));
}

#[test]
#[should_panic(expected = "missing ordinal for step input")]
fn rebuilt_remap_rejects_missing_predecessors() {
    let _call = factory::new(Off).remap_call(
        &union_with_unmapped_input(),
        StepRemap::Rebuilt(&[StepNumber::from(0_usize)]),
    );
}

#[test]
fn erased_remap_strips_step_identity_only_for_comparison() {
    let erased = factory::new(Off).remap_call(&union_with_unmapped_input(), StepRemap::Erased);
    assert_eq!(
        erased,
        OperatorCall::Union(UnionArguments {
            left: StepNumber::from(0_usize),
            right: StepNumber::from(0_usize),
            extra: Vec::new(),
        })
    );
}

#[test]
#[should_panic(expected = "cannot replace missing step")]
fn rewrite_rejects_missing_step() {
    empty_steps().extend([StepReplacement {
        step: StepNumber::from(0_usize),
        call: OperatorCall::Base(RelationInput::from(0_u32)),
        inputs: StepInputs(Vec::new()),
    }]);
}
