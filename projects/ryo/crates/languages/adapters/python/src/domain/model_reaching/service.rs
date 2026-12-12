//! The `reaching` service of the model: free functions named by verb that say which definitions of a name can reach a point of
//! the schedule, with no IO and no ports. Every definition that can reach is stated; none is preferred.

use super::interface::ModelReaching;
use super::types::{
    Binds, FlowCandidate, FlowReadState, FlowSource, MutationList, ReachModel, RegionRepeat,
};
use crate::domain::model_declarations::interface::ModelDeclarations as _;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_definitions::interface::ModelDefinitions as _;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_frames::interface::ModelFrames as _;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;

use crate::domain::model_frames::types::{Doubt, FrameCode, FrameModel, NameAbsence};
use crate::domain::model_lexical::constants::MODULE;

use crate::domain::model_lexical::types::{NameUse, NamespaceKey, NodeClass, ScopeForm};
use crate::domain::model_names::constants::NO_NAME;

use crate::domain::model::types::{AnnotatedDeclarations, BindingAction, BindingStep};
use crate::domain::model_names::types::NameCode;
use ruff_python_ast::AnyNodeRef;
use ryo_language::{Count, Position};

/// A bare annotation declares a name in a stub. In an executable module it leaves the value uninitialized.
fn binds(source: FlowSource<'_, '_, '_>, at: Position) -> Binds {
    if source.tree.declarations == AnnotatedDeclarations::Unbound
        && let Some(AnyNodeRef::StmtAnnAssign(statement)) =
            ModelLexicalService.node_at(source.tree, ModelLexicalService.parent_of(source.tree, at))
        && statement.value.is_none()
    {
        Binds::Nothing
    } else {
        Binds::Value
    }
}

/// Whether the region `region` can run `reference` again after a later binding inside the region.
fn repeats(source: FlowSource<'_, '_, '_>, reference: Position, region: Position) -> RegionRepeat {
    let tree = source.tree;
    let Some(node) = ModelLexicalService.node_at(source.tree, region) else {
        return RegionRepeat::Once;
    };
    let repeated = if matches!(node, AnyNodeRef::StmtWhile(_)) {
        true
    } else if let AnyNodeRef::StmtFor(statement) = node {
        let mut at = reference;
        loop {
            if at == region || at == MODULE {
                break false;
            }
            let parent = ModelLexicalService.parent_of(tree, at);
            if parent == region {
                break ModelLexicalService.id_of(&*statement.iter) != at;
            }
            at = parent;
        }
    } else if matches!(
        node,
        AnyNodeRef::ExprListComp(_)
            | AnyNodeRef::ExprSetComp(_)
            | AnyNodeRef::ExprDictComp(_)
            | AnyNodeRef::ExprGenerator(_)
    ) {
        let scope = ModelLexicalService.scope_at(source.lexical, reference);
        region <= scope && scope < ModelLexicalService.subtree_end_of(tree, region)
    } else {
        false
    };
    if repeated {
        RegionRepeat::Repeats
    } else {
        RegionRepeat::Once
    }
}

/// The name and the namespace the binding step at `at` changes.
fn mutated(source: FlowSource<'_, '_, '_>, at: Position) -> Option<NamespaceKey> {
    if let Some(definition) = ModelDefinitionsService.definition_of(source.definitions, at) {
        return Some(NamespaceKey {
            scope: definition.owner,
            name: definition.name,
        });
    }
    let name = ModelLexicalService.name_of(source.lexical, at);
    (name != NO_NAME).then(|| NamespaceKey {
        scope: ModelDeclarationsService.binding_scope(source.lexical, source.tree, at, name),
        name,
    })
}

/// The `model_reaching` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelReachingService;

impl ModelReaching for ModelReachingService {
    fn clear(&self, model: &mut ReachModel) {
        model.candidates.clear();
        model.mutations.clear();
        model.mutation_count = Count::from(0);
    }

    fn reach(
        &self,
        model: &mut ReachModel,
        frames: &FrameModel,
        source: FlowSource<'_, '_, '_>,
        frame: FrameCode,
        step: BindingStep,
        name: NameCode,
    ) -> FlowReadState {
        let reference = step.occurrence;
        model.candidates.clear();
        let classified = |count, absent, open| {
            if open {
                FlowReadState::Uncertain
            } else if count == 0 {
                FlowReadState::Unbound
            } else if absent {
                FlowReadState::PossiblyUnbound
            } else if count == 1 {
                FlowReadState::Unique
            } else {
                FlowReadState::Alternatives
            }
        };
        let deleting =
            ModelLexicalService.entry(&source.lexical.usage, reference) == NameUse::Delete;
        let initial = ModelLexicalService.scope_at(source.lexical, reference);
        let mut scope = ModelDeclarationsService.redirected(source.lexical, initial, name);
        let mut uncertain = false;
        let mut imported = false;
        loop {
            let form = ModelLexicalService
                .scope_form(ModelLexicalService.entry(&source.lexical.class, scope));
            let visible = scope == initial || form != Some(ScopeForm::Class);
            if visible
                && ModelFramesService
                    .wildcard_frame(frames, frame, scope)
                    .is_some()
            {
                imported = true;
            }
            if visible
                && let Some(found) =
                    ModelFramesService.lookup(frames, frame, NamespaceKey { scope, name })
            {
                for place in usize::from(found.start)..usize::from(found.end) {
                    if let Some(binding) = frames.arena.get(place).copied()
                        && binds(source, binding) == Binds::Value
                    {
                        model.candidates.push(FlowCandidate { binding, scope });
                    }
                }
                uncertain |= found.doubt == Doubt::Uncertain;
                if found.absence == NameAbsence::Present {
                    return classified(model.candidates.len(), false, uncertain);
                }
                if matches!(
                    form,
                    Some(
                        ScopeForm::Function
                            | ScopeForm::Lambda
                            | ScopeForm::Generator
                            | ScopeForm::Comprehension
                    )
                ) {
                    return classified(model.candidates.len(), true, uncertain);
                }
            }
            // A function-local slot masks outer bindings and builtins even before its first assignment or deletion.
            if matches!(step.action, BindingAction::Read | BindingAction::Delete)
                && matches!(
                    form,
                    Some(
                        ScopeForm::Function
                            | ScopeForm::Lambda
                            | ScopeForm::Generator
                            | ScopeForm::Comprehension
                    )
                )
            {
                let key = NamespaceKey { scope, name };
                if source.definitions.index.contains_key(&key) || model.mutations.contains_key(&key)
                {
                    return classified(model.candidates.len(), true, uncertain);
                }
            }
            if deleting {
                return classified(model.candidates.len(), true, uncertain || imported);
            }
            if scope == MODULE {
                break;
            }
            scope = ModelDeclarationsService.redirected(
                source.lexical,
                ModelLexicalService.scope_at(source.lexical, scope),
                name,
            );
        }
        if uncertain {
            return FlowReadState::Uncertain;
        }
        match ModelNamesService.builtin_of(source.names, name) {
            Some(since) if model.candidates.is_empty() => FlowReadState::Builtin(since),
            Some(since) => FlowReadState::DeclarationOrBuiltin(since),
            None => classified(model.candidates.len(), true, imported),
        }
    }

    fn refine(
        &self,
        model: &mut ReachModel,
        source: FlowSource<'_, '_, '_>,
        reference: Position,
        phase: Position,
        name: NameCode,
        state: FlowReadState,
    ) -> FlowReadState {
        let tree = source.tree;
        let key = NamespaceKey {
            scope: ModelDeclarationsService.binding_scope(source.lexical, tree, reference, name),
            name,
        };
        let Some(list) = model.mutations.get(&key).copied() else {
            return state;
        };
        let Some(relevant) = model
            .mutation_lists
            .get_mut(usize::from(list))
            .map(std::mem::take)
        else {
            return state;
        };
        let within = |inner: Position, region: Position| {
            region <= inner && inner < ModelLexicalService.subtree_end_of(tree, region)
        };
        let mut at = reference;
        let mut uncertain = false;
        loop {
            let handler =
                ModelLexicalService.entry(&source.lexical.class, at) == NodeClass::ExceptHandler;
            let widens = (handler || repeats(source, reference, at) == RegionRepeat::Repeats)
                && !(state == FlowReadState::Unique
                    && model
                        .candidates
                        .iter()
                        .all(|candidate| within(candidate.binding, at)));
            if widens {
                let protected = if handler {
                    ModelLexicalService
                        .node_at(source.tree, ModelLexicalService.parent_of(tree, at))
                } else {
                    None
                };
                for mutation in &relevant {
                    if mutation.phase != phase {
                        continue;
                    }
                    let inside = if handler {
                        if let Some(AnyNodeRef::StmtTry(statement)) = protected {
                            statement.body.iter().any(|each| {
                                within(mutation.occurrence, ModelLexicalService.id_of(each))
                            })
                        } else {
                            false
                        }
                    } else {
                        within(mutation.occurrence, at)
                    };
                    if !inside {
                        continue;
                    }
                    uncertain = true;
                    if mutation.action == BindingAction::Bind
                        && !model
                            .candidates
                            .iter()
                            .any(|candidate| candidate.binding == mutation.occurrence)
                    {
                        model.candidates.push(FlowCandidate {
                            binding: mutation.occurrence,
                            scope: key.scope,
                        });
                    }
                }
            }
            if at == phase || at == MODULE {
                break;
            }
            at = ModelLexicalService.parent_of(tree, at);
        }
        if let Some(slot) = model.mutation_lists.get_mut(usize::from(list)) {
            *slot = relevant;
        }
        if uncertain {
            FlowReadState::Uncertain
        } else {
            state
        }
    }

    type Builder<I: ryo_language::Instruments> = super::types::MutationBuilder<I>;

    fn builder<I>(&self, instruments: I) -> Self::Builder<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::MutationBuilder { instruments }
    }
}

impl<I: ryo_language::Instruments> super::interface::ListMutations
    for super::types::MutationBuilder<I>
{
    fn list_mutations(&self, model: &mut ReachModel, source: FlowSource<'_, '_, '_>) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(MutationBuilder.list_mutations)
            )));
        for step in &source.schedule.steps {
            if !matches!(
                step.action,
                BindingAction::Bind | BindingAction::Delete | BindingAction::Cleanup
            ) {
                continue;
            }
            let Some(key) = mutated(source, step.occurrence) else {
                continue;
            };
            let next =
                MutationList(u32::try_from(usize::from(model.mutation_count)).unwrap_or(u32::MAX));
            let list = *model.mutations.entry(key).or_insert(next);
            if list == next {
                model.mutation_count =
                    Count::from(usize::from(model.mutation_count).saturating_add(1));
                if let Some(reused) = model.mutation_lists.get_mut(usize::from(list)) {
                    reused.clear();
                } else {
                    model.mutation_lists.push(Vec::new());
                }
            }
            if let Some(found) = model.mutation_lists.get_mut(usize::from(list)) {
                found.push(*step);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
