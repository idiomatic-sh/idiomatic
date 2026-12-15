//! Unit tests for [`super::types::Steps`] and [`super::types::SharedSteps`].
use crate::expansion::concepts::state::service as state;
use crate::expansion::service as expansion;
use crate::expansion::service::{bases, calls, emit, emitted, readers, shape};
use crate::expansion::types::{SharedSteps, Steps, StepsInner};
use crate::lower::types::RuleEmit;
use ryo_operators::{
    OperatorCall, RelationInput, RuleOrdinal, StepInputs, StepNumber, UnionArguments,
};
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
        file_inventory: None,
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

    assert_eq!(calls(&steps).len(), 3, "three steps should be recorded");
    assert_eq!(
        readers(&steps, StepNumber::from(0_usize)),
        &[StepNumber::from(2_usize)],
        "step 0 should be read by step 2"
    );
    assert_eq!(
        emitted(&steps, StepNumber::from(2_usize)),
        Presence::Present,
        "step 2 should be marked emitted"
    );
    assert_eq!(
        emitted(&steps, StepNumber::from(99_usize)),
        Presence::Absent,
        "out-of-range step should default to absent emit"
    );
    assert!(
        bases(&steps, StepNumber::from(99_usize)).is_empty(),
        "out-of-range step should return empty base slice"
    );
    assert!(
        shape(&steps, StepNumber::from(99_usize))
            .as_ref()
            .is_empty(),
        "out-of-range step should fall back to empty shape"
    );
    assert!(
        matches!(emit(&steps, RuleOrdinal::from(0_u32)), RuleEmit::Unwritten),
        "unrecorded rule ordinal should fall back to unwritten emit"
    );

    let rewritten = OperatorCall::Union(UnionArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(0_usize),
        extra: Vec::new(),
    });
    expansion::replace(
        &mut steps,
        StepNumber::from(2_usize),
        rewritten,
        StepInputs(vec![StepNumber::from(0_usize), StepNumber::from(0_usize)]),
    );
    assert!(
        readers(&steps, StepNumber::from(1_usize)).is_empty(),
        "replaced step should detach old input reader edge"
    );
    assert_eq!(
        readers(&steps, StepNumber::from(0_usize)),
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
    let mut shared = SharedSteps::default();
    let first = state::intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(0_u32)));
    let duplicate =
        state::intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(0_u32)));
    let second = state::intern_shared(&mut shared, OperatorCall::Base(RelationInput::from(1_u32)));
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
    let remapped = state::remap_call(&raw_union, |step| {
        if step == StepNumber::from(10_usize) {
            first
        } else {
            second
        }
    });
    let merged_one = state::append_shared(&mut shared, &raw_union, |step| {
        if step == StepNumber::from(10_usize) {
            first
        } else {
            second
        }
    });
    let merged_two = state::intern_shared(&mut shared, remapped);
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
