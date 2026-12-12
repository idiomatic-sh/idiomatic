//! The `flow` service of the model: free functions named by verb, with no IO and no ports. The schedule is interpreted once:
//! each step that is about a name becomes an event, a read with the definitions that can reach it, or a binding with what it
//! shadows. It states what the language does; it selects nothing.

use super::interface::ModelFlow;
use super::types::{
    FlowContext, FlowEvent, FlowEventKind, FlowModel, FlowRead, FlowShadow, FlowState, FlowUse,
    KeyPlace, OpenBranch, ShadowForm, UseForm,
};
use crate::domain::model_declarations::interface::ModelDeclarations as _;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_definitions::interface::ModelDefinitions as _;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_frames::interface::ModelFrames as _;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_reaching::interface::ModelReaching as _;
use crate::domain::model_reaching::service::ModelReachingService;

use crate::domain::model_frames::types::{FrameCode, FrameModel, NameAbsence};
use crate::domain::model_lexical::constants::MODULE;

use crate::domain::model::types::{
    AnnotatedDeclarations, BindingAction, BindingPhaseKind, BindingStep,
};
use crate::domain::model_lexical::types::{AnnotationMark, NamespaceKey, NodeClass};
use crate::domain::model_names::constants::{NO_NAME, UNKNOWN_NAME};
use crate::domain::model_reaching::types::{FlowReadState, FlowSource, ReachModel};
use ryo_language::{Count, Integer, Position};
use std::collections::HashMap;

/// What the read at `at` is for: a type when it is inside an annotation of its phase.
fn read_context(
    source: FlowSource<'_, '_, '_>,
    at: Position,
    phase: Position,
    fallback: FlowContext,
) -> FlowContext {
    if fallback != FlowContext::Value {
        return fallback;
    }
    let mut above = at;
    loop {
        if ModelLexicalService.entry(&source.lexical.annotation, above) != AnnotationMark::Plain {
            return FlowContext::Type;
        }
        if above == phase || above == MODULE {
            return fallback;
        }
        above = ModelLexicalService.parent_of(source.tree, above);
    }
}

/// A read can use each initialized binding that reaches its lexical slot along a modeled execution path.
fn read(
    model: &mut FlowModel,
    source: FlowSource<'_, '_, '_>,
    frame: FrameCode,
    step: BindingStep,
    fallback: FlowContext,
) {
    let name = ModelLexicalService.name_of(source.lexical, step.occurrence);
    if name == NO_NAME {
        return;
    }
    let context = read_context(source, step.occurrence, step.phase, fallback);
    let reached =
        ModelReachingService.reach(&mut model.reach, &model.frames, source, frame, step, name);
    let state = ModelReachingService.refine(
        &mut model.reach,
        source,
        step.occurrence,
        step.phase,
        name,
        reached,
    );
    let form = if state == FlowReadState::Unique {
        UseForm::Unique
    } else {
        UseForm::Alternative
    };
    model.reads.push(FlowRead {
        at: step.occurrence,
        name,
        scope: ModelLexicalService.scope_at(source.lexical, step.occurrence),
        phase: step.phase,
        context,
        state,
    });
    for candidate in &model.reach.candidates {
        model.uses.push(FlowUse {
            at: step.occurrence,
            binding: candidate.binding,
            scope: candidate.scope,
            phase: step.phase,
            context,
            form,
        });
    }
}

/// Assigning a name replaces each reaching value in its namespace and can shadow a name in an outer scope.
fn bind(
    model: &mut FlowModel,
    source: FlowSource<'_, '_, '_>,
    frame: FrameCode,
    step: BindingStep,
) {
    let Some(definition) = ModelDefinitionsService
        .definition_of(source.definitions, step.occurrence)
        .copied()
    else {
        return;
    };
    let key = NamespaceKey {
        scope: definition.owner,
        name: definition.name,
    };
    let prior = ModelFramesService.lookup(&model.frames, frame, key);
    if let Some(found) = prior {
        for place in usize::from(found.start)..usize::from(found.end) {
            if let Some(previous) = model.frames.arena.get(place).copied()
                && previous != step.occurrence
            {
                model.shadows.push(FlowShadow {
                    binding: step.occurrence,
                    previous,
                    scope: definition.owner,
                    previous_scope: definition.owner,
                    phase: step.phase,
                    form: ShadowForm::Replacement,
                });
            }
        }
    }
    let _: FlowReadState = ModelReachingService.reach(
        &mut model.reach,
        &model.frames,
        source,
        frame,
        step,
        definition.name,
    );
    for candidate in &model.reach.candidates {
        if candidate.scope != definition.owner {
            model.shadows.push(FlowShadow {
                binding: step.occurrence,
                previous: candidate.binding,
                scope: definition.owner,
                previous_scope: candidate.scope,
                phase: step.phase,
                form: ShadowForm::Lexical,
            });
        }
    }
    if step.action == BindingAction::Bind {
        ModelFramesService.assign(
            &mut model.frames,
            frame,
            key,
            step.occurrence,
            NameAbsence::Present,
        );
    } else if step.action == BindingAction::Annotation && prior.is_none() {
        // A stub's declaration declares the name; a module's gives it no value.
        let absence = match source.tree.declarations {
            AnnotatedDeclarations::Declared => NameAbsence::Present,
            AnnotatedDeclarations::Unbound => NameAbsence::Absent,
        };
        ModelFramesService.assign(&mut model.frames, frame, key, step.occurrence, absence);
    } else {
        // An annotation of a name the namespace already holds changes nothing.
    }
}

/// Records the events of a `global` or `nonlocal` statement: one per name it declares.
fn declare(
    model: &mut FlowModel,
    source: FlowSource<'_, '_, '_>,
    step: BindingStep,
    ordinal: Integer,
    kind: FlowEventKind,
) {
    let tree = source.tree;
    let end = ModelLexicalService.subtree_end_of(tree, step.occurrence);
    let mut child = Position::from(u32::from(step.occurrence).saturating_add(1));
    while child < end {
        if ModelLexicalService.entry(&source.lexical.class, child) == NodeClass::Identifier {
            let name = ModelLexicalService.name_of(source.lexical, child);
            model.events.push(FlowEvent {
                at: child,
                name,
                scope: ModelDeclarationsService.binding_scope(source.lexical, tree, child, name),
                phase: step.phase,
                ordinal,
                kind,
                lexical: ModelDeclarationsService.lexical_scope(source.lexical, tree, child),
            });
        }
        child = ModelLexicalService.subtree_end_of(tree, child);
    }
}

/// Interprets one step that is about a name: records its event, then what it reads or changes.
fn observe(
    model: &mut FlowModel,
    source: FlowSource<'_, '_, '_>,
    frame: FrameCode,
    step: BindingStep,
    ordinal: Integer,
    reading: FlowContext,
) {
    let tree = source.tree;
    let definition = ModelDefinitionsService
        .definition_of(source.definitions, step.occurrence)
        .copied();
    let kind = match step.action {
        BindingAction::Read => FlowEventKind::Read,
        BindingAction::Bind if definition.is_some_and(|found| found.name == UNKNOWN_NAME) => {
            FlowEventKind::Wildcard
        }
        BindingAction::Bind => FlowEventKind::Bind,
        BindingAction::Annotation => FlowEventKind::Annotation,
        BindingAction::Delete => FlowEventKind::Delete,
        BindingAction::Cleanup => FlowEventKind::Cleanup,
        BindingAction::Global => {
            return declare(model, source, step, ordinal, FlowEventKind::Global);
        }
        BindingAction::Nonlocal => {
            return declare(model, source, step, ordinal, FlowEventKind::Nonlocal);
        }
        BindingAction::BeginPhase
        | BindingAction::EndPhase
        | BindingAction::BeginAlternatives
        | BindingAction::NextAlternative
        | BindingAction::EndAlternatives => return,
    };
    let name = definition.map_or_else(
        || ModelLexicalService.name_of(source.lexical, step.occurrence),
        |found| found.name,
    );
    if name == NO_NAME {
        return;
    }
    let scope = if kind == FlowEventKind::Read {
        ModelLexicalService.scope_at(source.lexical, step.occurrence)
    } else {
        definition.map_or_else(
            || ModelDeclarationsService.binding_scope(source.lexical, tree, step.occurrence, name),
            |found| found.owner,
        )
    };
    let written_in_scope = kind == FlowEventKind::Read
        || matches!(
            ModelLexicalService.entry(&source.lexical.class, step.occurrence),
            NodeClass::Parameter
                | NodeClass::TypeVar
                | NodeClass::TypeVarTuple
                | NodeClass::ParamSpec
        );
    let lexical = if written_in_scope {
        scope
    } else {
        ModelDeclarationsService.lexical_scope(source.lexical, tree, step.occurrence)
    };
    model.events.push(FlowEvent {
        at: step.occurrence,
        name,
        scope,
        phase: step.phase,
        ordinal,
        kind,
        lexical,
    });
    let key = NamespaceKey { scope, name };
    match kind {
        FlowEventKind::Wildcard => ModelFramesService.wildcard(&mut model.frames, frame, scope),
        FlowEventKind::Read => read(model, source, frame, step, reading),
        FlowEventKind::Bind | FlowEventKind::Annotation => bind(model, source, frame, step),
        FlowEventKind::Delete => {
            read(model, source, frame, step, FlowContext::Deletion);
            ModelFramesService.delete(&mut model.frames, frame, key);
        }
        FlowEventKind::Cleanup => ModelFramesService.delete(&mut model.frames, frame, key),
        FlowEventKind::Global | FlowEventKind::Nonlocal => {}
    }
}

/// Forgets the file, keeping the buffers.
fn clear(model: &mut FlowModel) {
    model.events.clear();
    model.reads.clear();
    model.uses.clear();
    model.shadows.clear();
    model.state = FlowState::Complete;
    ModelFramesService.clear(&mut model.frames);
    ModelReachingService.clear(&mut model.reach);
    model.phase_frames.clear();
    model.branches.clear();
    model.arms.clear();
}

/// Soft capacity for retained `FrameModel` slots and reaching arena between files.
const SOFT_CAP_FLOW_SLOTS: usize = 16_384;

/// Soft capacity for retained `FrameModel` frame entries and `ReachModel` mutation lists.
const SOFT_CAP_FLOW_FRAMES: usize = 2_048;

/// Soft capacity for retained `ReachModel::mutations` hash map between files.
const SOFT_CAP_FLOW_MUTATIONS: usize = 8_192;

/// Releases interpreter-only scratch (`frames`, `reach`, `phase_frames`, `branches`, `arms`)
/// immediately once flow interpretation finishes so oversized buffers never overlap with fillers
/// or persist across files.
fn release_flow_scratch(model: &mut FlowModel) {
    let frames_oversized = model.frames.frames.capacity() > SOFT_CAP_FLOW_FRAMES
        || model.frames.slots.capacity() > SOFT_CAP_FLOW_SLOTS
        || model.frames.arena.capacity() > SOFT_CAP_FLOW_SLOTS
        || model.frames.union.capacity() > SOFT_CAP_FLOW_FRAMES
        || model.frames.keys.capacity() > SOFT_CAP_FLOW_FRAMES;
    if frames_oversized {
        model.frames = FrameModel::default();
    } else {
        ModelFramesService.clear(&mut model.frames);
        for frame in &mut model.frames.frames {
            if frame.touched.capacity() > SOFT_CAP_FLOW_FRAMES {
                frame.touched.shrink_to(SOFT_CAP_FLOW_FRAMES);
            }
            if frame.hazards.capacity() > SOFT_CAP_FLOW_FRAMES {
                frame.hazards.shrink_to(SOFT_CAP_FLOW_FRAMES);
            }
        }
    }
    let reach_oversized = model.reach.mutations.capacity() > SOFT_CAP_FLOW_MUTATIONS
        || model.reach.mutation_lists.capacity() > SOFT_CAP_FLOW_FRAMES
        || model.reach.candidates.capacity() > SOFT_CAP_FLOW_FRAMES;
    if reach_oversized {
        model.reach = ReachModel::default();
    } else {
        ModelReachingService.clear(&mut model.reach);
        for list in &mut model.reach.mutation_lists {
            if list.capacity() > SOFT_CAP_FLOW_FRAMES {
                list.shrink_to(SOFT_CAP_FLOW_FRAMES);
            }
        }
    }
    if model.phase_frames.capacity() > SOFT_CAP_FLOW_FRAMES {
        model.phase_frames = HashMap::default();
    } else {
        model.phase_frames.clear();
    }
    model.branches.clear();
    if model.branches.capacity() > SOFT_CAP_FLOW_FRAMES {
        model.branches.shrink_to(SOFT_CAP_FLOW_FRAMES);
    }
    model.arms.clear();
    if model.arms.capacity() > SOFT_CAP_FLOW_FRAMES {
        model.arms.shrink_to(SOFT_CAP_FLOW_FRAMES);
    }
}

/// Runs the schedule interpreter populating `model.events`, `reads`, `uses`, and `shadows`.
fn interpret_schedule(model: &mut FlowModel, source: FlowSource<'_, '_, '_>) {
    clear(model);
    ModelReachingService.list_mutations(&mut model.reach, source);
    model.state = FlowState::Incomplete;
    let mut frame: Option<FrameCode> = None;
    let mut later = 0_usize;
    // What a read of the phase in hand is for before its annotations are looked at: a type in a phase that is a type
    // expression (a postponed annotation, the expression of a string read as a type).
    let mut reading = FlowContext::Value;
    for (cursor, step) in source.schedule.steps.iter().enumerate() {
        match step.action {
            BindingAction::BeginPhase => {
                let parent = if cursor == 0 {
                    None
                } else {
                    let task = source.schedule.phases.get(later);
                    later = later.saturating_add(1);
                    reading = if task.is_some_and(|phase| phase.kind == BindingPhaseKind::Type) {
                        FlowContext::Type
                    } else {
                        FlowContext::Value
                    };
                    let Some(found) =
                        task.and_then(|phase| model.phase_frames.get(&phase.parent).copied())
                    else {
                        return;
                    };
                    Some(found)
                };
                frame = Some(ModelFramesService.open(&mut model.frames, parent));
            }
            BindingAction::EndPhase => {
                if !model.branches.is_empty() {
                    return;
                }
                if let Some(finished) = frame.take() {
                    let _: Option<FrameCode> = model.phase_frames.insert(step.occurrence, finished);
                }
            }
            BindingAction::BeginAlternatives => {
                let Some(current) = frame else {
                    return;
                };
                model.branches.push(OpenBranch {
                    target: current,
                    arms: Count::from(model.arms.len()),
                });
                frame = Some(ModelFramesService.open(&mut model.frames, Some(current)));
            }
            BindingAction::NextAlternative => {
                let (Some(branch), Some(arm)) = (model.branches.last().copied(), frame) else {
                    return;
                };
                model.arms.push(arm);
                frame = Some(ModelFramesService.open(&mut model.frames, Some(branch.target)));
            }
            BindingAction::EndAlternatives => {
                let (Some(branch), Some(arm)) = (model.branches.pop(), frame) else {
                    return;
                };
                model.arms.push(arm);
                ModelFramesService.join(
                    &mut model.frames,
                    branch.target,
                    model
                        .arms
                        .get(usize::from(branch.arms)..)
                        .unwrap_or_default(),
                );
                model.arms.truncate(usize::from(branch.arms));
                frame = Some(branch.target);
            }
            BindingAction::Read
            | BindingAction::Bind
            | BindingAction::Annotation
            | BindingAction::Delete
            | BindingAction::Cleanup
            | BindingAction::Global
            | BindingAction::Nonlocal => {
                let Some(current) = frame else {
                    return;
                };
                let ordinal = Integer::from(i64::try_from(cursor).unwrap_or(i64::MAX));
                observe(model, source, current, *step, ordinal, reading);
            }
        }
    }
    model.state = FlowState::Complete;
}

/// The `model_flow` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelFlowService;

impl ModelFlow for ModelFlowService {
    fn build(&self, model: &mut FlowModel, source: FlowSource<'_, '_, '_>) {
        interpret_schedule(model, source);
        release_flow_scratch(model);
    }

    fn list_reads(&self, model: &mut FlowModel) {
        model.reads_by_name.clear();
        model
            .reads_by_name
            .extend(model.reads.iter().enumerate().map(|(at, read)| KeyPlace {
                key: read.name,
                at: Count::from(at),
            }));
        model.reads_by_name.sort_unstable();
    }

    fn list_shadows(&self, model: &mut FlowModel) {
        model.shadows_by_binding.clear();
        model
            .shadows_by_binding
            .extend(
                model
                    .shadows
                    .iter()
                    .enumerate()
                    .map(|(at, shadow)| KeyPlace {
                        key: shadow.binding,
                        at: Count::from(at),
                    }),
            );
        model.shadows_by_binding.sort_unstable();
    }

    fn list_reads_by_node(&self, model: &mut FlowModel) {
        model.reads_by_node.clear();
        model
            .reads_by_node
            .extend(model.reads.iter().enumerate().map(|(at, read)| KeyPlace {
                key: read.at,
                at: Count::from(at),
            }));
        model.reads_by_node.sort_unstable();
    }

    fn listed<'a, K>(&self, list: &'a [KeyPlace<K>], key: K) -> impl Iterator<Item = Count> + 'a
    where
        K: Copy + Ord,
    {
        let from = list.partition_point(|each| each.key < key);
        list.get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(move |each| each.key == key)
            .map(|each| each.at)
    }
}
