//! The `flow` service of the model: bound to the provider's semantic operations. The schedule is interpreted once:
//! each step that is about a name becomes an event, a read with the definitions that can reach it, or a binding with what it
//! shadows. It states what the language does; it selects nothing.
use super::interface::{BuildFlowServicePort, FlowIndexServicePort, ModelFlowServicePort};
use super::types::{
    FlowContext, FlowEvent, FlowEventKind, FlowModel, FlowRead, FlowShadow, FlowState, FlowUse,
    KeyPlace, ShadowForm, UseForm,
};
use crate::domain::model::types::{
    AnnotatedDeclarations, BindingAction, BindingPhaseKind, BindingStep,
};
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_frames::interface::{
    FrameTraversalServicePort as _, ModelFramesServicePort,
};
use crate::domain::model_frames::types::{FrameAction, FrameCode, NameAbsence};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{AnnotationMark, NamespaceKey, NodeClass};
use crate::domain::model_names::constants::{NO_NAME, UNKNOWN_NAME};
use crate::domain::model_names::types::NameCode;
use crate::domain::model_reaching::interface::ModelReachingServicePort;
use crate::domain::model_reaching::types::{FlowReadState, FlowSource};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::PointName;
use ryo_language::Position;

/// Bound flow pass for a whole file.
#[derive(Clone, Debug)]
pub(super) struct ModelFlowService<I, L, D, C, F, R> {
    /// Lexical operations.
    lexical: L,
    /// Definition lookup.
    definitions: D,
    /// Scope redirects.
    declarations: C,
    /// Control frames shared with reaching definitions.
    frames: F,
    /// Candidates that can reach a read.
    reaching: R,
    /// Kit selected by the provider.
    instruments: I,
}
impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: ModelDefinitionsServicePort,
    C: ModelDeclarationsServicePort,
    F: ModelFramesServicePort,
    R: ModelReachingServicePort,
> ModelFlowService<I, L, D, C, F, R>
{
    /// Bind the provider's semantic operations and measuring kit.
    #[must_use = "returns the bound flow pass"]
    pub(super) const fn new(
        lexical: L,
        definitions: D,
        declarations: C,
        frames: F,
        reaching: R,
        instruments: I,
    ) -> Self {
        Self {
            lexical,
            definitions,
            declarations,
            frames,
            reaching,
            instruments,
        }
    }

    /// What the read at `at` is for: a type when it is inside an annotation of its phase.
    fn read_context(
        &self,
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
            if self.lexical.entry(&source.lexical.annotation, above) != AnnotationMark::Plain {
                return FlowContext::Type;
            }
            if above == phase || above == MODULE {
                return fallback;
            }
            above = self.lexical.parent_of(source.tree, above);
        }
    }

    /// A read can use each initialized binding that reaches its lexical slot along a modeled execution path.
    fn read(
        &self,
        model: &mut FlowModel,
        source: FlowSource<'_, '_, '_>,
        frame: FrameCode,
        step: BindingStep,
        fallback: FlowContext,
    ) {
        let name = self.lexical.name_of(source.lexical, step.occurrence);
        if name == NO_NAME {
            return;
        }
        let context = self.read_context(source, step.occurrence, step.phase, fallback);
        let reached = self.reaching.reach(
            &mut model.reach,
            &model.control.frames,
            source,
            frame,
            step,
            name,
        );
        let state = self.reaching.refine(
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
            scope: self.lexical.scope_at(source.lexical, step.occurrence),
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
        &self,
        model: &mut FlowModel,
        source: FlowSource<'_, '_, '_>,
        frame: FrameCode,
        step: BindingStep,
    ) {
        let crate::domain::model_definitions::types::FoundDefinition::Defined(&definition) = self
            .definitions
            .definition_of(source.definitions, step.occurrence)
        else {
            return;
        };
        let key = NamespaceKey {
            scope: definition.owner,
            name: definition.name,
        };
        let prior = self.frames.lookup(&model.control.frames, frame, key);
        if let crate::domain::model_frames::types::FrameLookup::Found(found) = prior {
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
        let _: FlowReadState = self.reaching.reach(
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
            self.frames.assign(
                &mut model.control.frames,
                frame,
                key,
                step.occurrence,
                NameAbsence::Present,
            );
        } else if step.action == BindingAction::Annotation
            && prior == crate::domain::model_frames::types::FrameLookup::Unbound
        {
            // A stub's declaration declares the name; a module's gives it no value.
            let absence = match source.tree.declarations {
                AnnotatedDeclarations::Declared => NameAbsence::Present,
                AnnotatedDeclarations::Unbound => NameAbsence::Absent,
            };
            self.frames.assign(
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
        &self,
        model: &mut FlowModel,
        source: FlowSource<'_, '_, '_>,
        step: BindingStep,
        ordinal: Integer,
        kind: FlowEventKind,
    ) {
        let tree = source.tree;
        let end = self.lexical.subtree_end_of(tree, step.occurrence);
        let mut child = Position::from(u32::from(step.occurrence).saturating_add(1));
        while child < end {
            if self.lexical.entry(&source.lexical.class, child) == NodeClass::Identifier {
                let name = self.lexical.name_of(source.lexical, child);
                model.events.push(FlowEvent {
                    at: child,
                    name,
                    scope: self
                        .declarations
                        .binding_scope(source.lexical, tree, child, name),
                    phase: step.phase,
                    ordinal,
                    kind,
                    lexical: self.declarations.lexical_scope(source.lexical, tree, child),
                });
            }
            child = self.lexical.subtree_end_of(tree, child);
        }
    }

    /// Interprets one step that is about a name: records its event, then what it reads or changes.
    fn observe(
        &self,
        model: &mut FlowModel,
        source: FlowSource<'_, '_, '_>,
        frame: FrameCode,
        step: BindingStep,
        ordinal: Integer,
        reading: FlowContext,
    ) {
        let tree = source.tree;
        let definition = Option::<&_>::from(
            self.definitions
                .definition_of(source.definitions, step.occurrence),
        )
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
                return self.declare(model, source, step, ordinal, FlowEventKind::Global);
            }
            BindingAction::Nonlocal => {
                return self.declare(model, source, step, ordinal, FlowEventKind::Nonlocal);
            }
            BindingAction::BeginPhase
            | BindingAction::EndPhase
            | BindingAction::BeginAlternatives
            | BindingAction::NextAlternative
            | BindingAction::EndAlternatives => return,
        };
        let name = definition.map_or_else(
            || self.lexical.name_of(source.lexical, step.occurrence),
            |found| found.name,
        );
        if name == NO_NAME {
            return;
        }
        let scope = if kind == FlowEventKind::Read {
            self.lexical.scope_at(source.lexical, step.occurrence)
        } else {
            definition.map_or_else(
                || {
                    self.declarations
                        .binding_scope(source.lexical, tree, step.occurrence, name)
                },
                |found| found.owner,
            )
        };
        let written_in_scope = kind == FlowEventKind::Read
            || matches!(
                self.lexical.entry(&source.lexical.class, step.occurrence),
                NodeClass::Parameter
                    | NodeClass::TypeVar
                    | NodeClass::TypeVarTuple
                    | NodeClass::ParamSpec
            );
        let lexical = if written_in_scope {
            scope
        } else {
            self.declarations
                .lexical_scope(source.lexical, tree, step.occurrence)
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
                self.frames
                    .wildcard(&mut model.control.frames, frame, scope);
            }
            FlowEventKind::Read => self.read(model, source, frame, step, reading),
            FlowEventKind::Bind | FlowEventKind::Annotation => {
                self.bind(model, source, frame, step);
            }
            FlowEventKind::Delete => {
                self.read(model, source, frame, step, FlowContext::Deletion);
                self.frames.delete(&mut model.control.frames, frame, key);
            }
            FlowEventKind::Cleanup => self.frames.delete(&mut model.control.frames, frame, key),
            FlowEventKind::Global | FlowEventKind::Nonlocal => {}
        }
    }
    /// Forgets the file, keeping the buffers.
    fn clear(&self, model: &mut FlowModel) {
        model.events.clear();
        model.reads.clear();
        model.uses.clear();
        model.shadows.clear();
        model.state = FlowState::Complete;
        self.frames.clear(&mut model.control.frames);
        self.reaching.clear(&mut model.reach);
        model.control.phase_frames.clear();
        model.control.branches.clear();
        model.control.arms.clear();
    }
}
impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: ModelDefinitionsServicePort,
    C: ModelDeclarationsServicePort,
    F: ModelFramesServicePort,
    R: ModelReachingServicePort,
> ModelFlowServicePort for ModelFlowService<I, L, D, C, F, R>
{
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
}

impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: ModelDefinitionsServicePort,
    C: ModelDeclarationsServicePort,
    F: ModelFramesServicePort,
    R: ModelReachingServicePort,
> BuildFlowServicePort for ModelFlowService<I, L, D, C, F, R>
{
    fn build(&self, model: &mut FlowModel, source: FlowSource<'_, '_, '_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Preserve the published replay identity of the previously separate pass.
            stringify!(FlowBuilder.build)
        )));
        self.clear(model);
        self.reaching.list_mutations(&mut model.reach, source);
        model.state = FlowState::Incomplete;
        {
            let mut traversal = self.frames.interpret(source.schedule);
            while let crate::domain::model_frames::types::FrameStep::Action(action) =
                traversal.advance(&mut model.control)
            {
                match action {
                    FrameAction::Complete => {
                        model.state = FlowState::Complete;
                        break;
                    }
                    FrameAction::Name {
                        frame,
                        step,
                        ordinal,
                        phase,
                    } => {
                        let reading = if phase == Some(BindingPhaseKind::Type) {
                            FlowContext::Type
                        } else {
                            FlowContext::Value
                        };
                        self.observe(model, source, frame, step, ordinal, reading);
                    }
                }
            }
        }
        self.instruments.leave(mark, &[]);
    }
}

/// Places of a particular key in one of the sorted flow indexes.
fn listed<K>(list: &[KeyPlace<K>], key: K) -> impl Iterator<Item = Count>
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

impl<I, L, D, C, F, R> FlowIndexServicePort for ModelFlowService<I, L, D, C, F, R> {
    fn reads_of(&self, flow: &FlowModel, name: NameCode) -> impl Iterator<Item = Count> {
        listed(&flow.reads_by_name, name)
    }
    fn shadows_of(&self, flow: &FlowModel, binding: Position) -> impl Iterator<Item = Count> {
        listed(&flow.shadows_by_binding, binding)
    }
    fn references_of(&self, flow: &FlowModel, reference: Position) -> impl Iterator<Item = Count> {
        listed(&flow.reads_by_node, reference)
    }
}
