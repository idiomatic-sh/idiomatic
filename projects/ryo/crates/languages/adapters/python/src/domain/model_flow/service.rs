//! The `flow` service of the model: free functions named by verb, with no IO and no ports. The schedule is interpreted once:
//! each step that is about a name becomes an event, a read with the definitions that can reach it, or a binding with what it
//! shadows. It states what the language does; it selects nothing.

use super::interface::ModelFlow;
use super::types::{
    FlowContext, FlowEvent, FlowEventKind, FlowEvents, FlowModel, FlowRead, FlowShadow, FlowState,
    FlowUse, KeyPlace, ShadowForm, UseForm,
};
use crate::domain::model_declarations::interface::ModelDeclarations as _;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_definitions::interface::ModelDefinitions as _;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_frames::interface::{FrameEvents, InterpretFrames as _, ModelFrames as _};
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_frames::types::FrameState;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_reaching::interface::{ListMutations as _, ModelReaching as _};
use crate::domain::model_reaching::service::ModelReachingService;

use crate::domain::model_frames::types::{FrameCode, NameAbsence};
use crate::domain::model_lexical::constants::MODULE;

use crate::domain::model::types::{
    AnnotatedDeclarations, BindingAction, BindingPhaseKind, BindingStep,
};
use crate::domain::model_lexical::types::{AnnotationMark, NamespaceKey, NodeClass};
use crate::domain::model_names::constants::{NO_NAME, UNKNOWN_NAME};
use crate::domain::model_reaching::types::{FlowReadState, FlowSource};
use ryo_language::{Count, Integer, Position};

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
    let reached = ModelReachingService.reach(
        &mut model.reach,
        &model.control.frames,
        source,
        frame,
        step,
        name,
    );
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
    let prior = ModelFramesService.lookup(&model.control.frames, frame, key);
    if let Some(found) = prior {
        for place in usize::from(found.start)..usize::from(found.end) {
            if let Some(previous) = model.control.frames.arena.get(place).copied()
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
        &model.control.frames,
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
            &mut model.control.frames,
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
        ModelFramesService.assign(
            &mut model.control.frames,
            frame,
            key,
            step.occurrence,
            absence,
        );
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
        FlowEventKind::Wildcard => {
            ModelFramesService.wildcard(&mut model.control.frames, frame, scope);
        }
        FlowEventKind::Read => read(model, source, frame, step, reading),
        FlowEventKind::Bind | FlowEventKind::Annotation => bind(model, source, frame, step),
        FlowEventKind::Delete => {
            read(model, source, frame, step, FlowContext::Deletion);
            ModelFramesService.delete(&mut model.control.frames, frame, key);
        }
        FlowEventKind::Cleanup => ModelFramesService.delete(&mut model.control.frames, frame, key),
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
    ModelFramesService.clear(&mut model.control.frames);
    ModelReachingService.clear(&mut model.reach);
    model.control.phase_frames.clear();
    model.control.branches.clear();
    model.control.arms.clear();
}

/// The `model_flow` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelFlowService;

impl ModelFlow for ModelFlowService {
    type Builder<I: ryo_language::Instruments> = super::types::FlowBuilder<I>;

    fn builder<I>(
        &self,
        instruments: I,
        mutations: crate::domain::model_reaching::types::MutationBuilder<I>,
    ) -> Self::Builder<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::FlowBuilder {
            mutations,
            instruments,
        }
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

impl<I: ryo_language::Instruments> super::interface::BuildFlow for super::types::FlowBuilder<I> {
    fn build(&self, model: &mut FlowModel, source: FlowSource<'_, '_, '_>) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FlowBuilder.build)
            )));
        clear(model);
        self.mutations.list_mutations(&mut model.reach, source);
        model.state = FlowState::Incomplete;
        let events = FlowEvents {
            model,
            source,
            reading: FlowContext::Value,
        };
        if ModelFramesService
            .interpreter(&self.instruments, events)
            .interpret(source.schedule)
            .is_some()
        {
            model.state = FlowState::Complete;
        }
        self.instruments.leave(mark, &[]);
    }
}

impl FrameEvents for FlowEvents<'_, '_, '_, '_> {
    fn control(&mut self) -> &mut FrameState {
        &mut self.model.control
    }
    fn begin_phase(&mut self, kind: BindingPhaseKind) {
        self.reading = if kind == BindingPhaseKind::Type {
            FlowContext::Type
        } else {
            FlowContext::Value
        };
    }
    fn observe(&mut self, frame: FrameCode, step: BindingStep, ordinal: Integer) {
        observe(self.model, self.source, frame, step, ordinal, self.reading);
    }
}
