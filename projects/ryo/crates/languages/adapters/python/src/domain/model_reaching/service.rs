//! The `reaching` service of the model: determines which definitions of a name can reach a point of
//! the schedule using the provider’s scope, name and frame operations. Every definition that can reach is stated; none is preferred.
use super::interface::{ListMutationsServicePort, ModelReachingServicePort};
use super::types::{
    Binds, FlowCandidate, FlowReadState, FlowSource, MutationList, ReachModel, RegionRepeat,
};
use crate::domain::model::types::{AnnotatedDeclarations, BindingAction, BindingStep};
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_frames::interface::FrameLookupServicePort;
use crate::domain::model_frames::types::{
    Doubt, FrameCode, FrameLookup, FrameModel, NameAbsence, WildcardFrame,
};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{
    NameUse, NamespaceKey, NodeClass, ScopeForm, ScopeOpening,
};
use crate::domain::model_names::constants::NO_NAME;
use crate::domain::model_names::interface::ModelNamesServicePort;
use crate::domain::model_names::types::{BuiltinVersion, NameCode};
use ruff_python_ast::AnyNodeRef;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// Bound reaching pass for a whole file.
#[derive(Clone, Debug)]
pub(super) struct ModelReachingService<I, L, D, C, F, N> {
    /// Lexical operations.
    lexical: L,
    /// Definition lookup.
    definitions: D,
    /// Scope redirects.
    declarations: C,
    /// Control frames shared with reaching definitions.
    frames: F,
    /// Interned names.
    names: N,
    /// Kit selected by the provider.
    instruments: I,
}
impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: ModelDefinitionsServicePort,
    C: ModelDeclarationsServicePort,
    F: FrameLookupServicePort,
    N: ModelNamesServicePort,
> ModelReachingService<I, L, D, C, F, N>
{
    /// Bind the provider's semantic operations and measuring kit.
    #[must_use = "returns the bound reaching pass"]
    pub(super) const fn new(
        lexical: L,
        definitions: D,
        declarations: C,
        frames: F,
        names: N,
        instruments: I,
    ) -> Self {
        Self {
            lexical,
            definitions,
            declarations,
            frames,
            names,
            instruments,
        }
    }

    /// A bare annotation declares a name in a stub. In an executable module it leaves the value uninitialized.
    fn binds(&self, source: FlowSource<'_, '_, '_>, at: Position) -> Binds {
        if source.tree.declarations == AnnotatedDeclarations::Unbound
            && let crate::domain::node::types::FoundNode::Present(AnyNodeRef::StmtAnnAssign(
                statement,
            )) = self
                .lexical
                .node_at(source.tree, self.lexical.parent_of(source.tree, at))
            && statement.value.is_none()
        {
            Binds::Nothing
        } else {
            Binds::Value
        }
    }

    /// Whether the region `region` can run `reference` again after a later binding inside the region.
    fn repeats(
        &self,
        source: FlowSource<'_, '_, '_>,
        reference: Position,
        region: Position,
    ) -> RegionRepeat {
        let tree = source.tree;
        let crate::domain::node::types::FoundNode::Present(node) =
            self.lexical.node_at(source.tree, region)
        else {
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
                let parent = self.lexical.parent_of(tree, at);
                if parent == region {
                    break self.lexical.id_of(&*statement.iter) != at;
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
            let scope = self.lexical.scope_at(source.lexical, reference);
            region <= scope && scope < self.lexical.subtree_end_of(tree, region)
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
    fn mutated(&self, source: FlowSource<'_, '_, '_>, at: Position) -> Option<NamespaceKey> {
        if let crate::domain::model_definitions::types::FoundDefinition::Defined(definition) =
            self.definitions.definition_of(source.definitions, at)
        {
            return Some(NamespaceKey {
                scope: definition.owner,
                name: definition.name,
            });
        }
        let name = self.lexical.name_of(source.lexical, at);
        (name != NO_NAME).then(|| NamespaceKey {
            scope: self
                .declarations
                .binding_scope(source.lexical, source.tree, at, name),
            name,
        })
    }
}
impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: ModelDefinitionsServicePort,
    C: ModelDeclarationsServicePort,
    F: FrameLookupServicePort,
    N: ModelNamesServicePort,
> ModelReachingServicePort for ModelReachingService<I, L, D, C, F, N>
{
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
        let deleting = self.lexical.entry(&source.lexical.usage, reference) == NameUse::Delete;
        let initial = self.lexical.scope_at(source.lexical, reference);
        let mut scope = self.declarations.redirected(source.lexical, initial, name);
        let mut uncertain = false;
        let mut imported = false;
        loop {
            let form = self
                .lexical
                .scope_form(self.lexical.entry(&source.lexical.class, scope));
            let visible = scope == initial || form != ScopeOpening::Opens(ScopeForm::Class);
            let is_local_scope = matches!(
                form,
                ScopeOpening::Opens(
                    ScopeForm::Function
                        | ScopeForm::Lambda
                        | ScopeForm::Generator
                        | ScopeForm::Comprehension
                )
            );
            if visible
                && matches!(
                    self.frames.wildcard_frame(frames, frame, scope),
                    WildcardFrame::Recorded(_)
                )
            {
                imported = true;
            }
            if visible
                && let FrameLookup::Found(found) =
                    self.frames
                        .lookup(frames, frame, NamespaceKey { scope, name })
            {
                for place in usize::from(found.start)..usize::from(found.end) {
                    if let Some(binding) = frames.arena.get(place).copied()
                        && self.binds(source, binding) == Binds::Value
                    {
                        model.candidates.push(FlowCandidate { binding, scope });
                    }
                }
                uncertain |= found.doubt == Doubt::Uncertain;
                if found.absence == NameAbsence::Present {
                    return classified(model.candidates.len(), false, uncertain);
                }
                if is_local_scope {
                    return classified(model.candidates.len(), true, uncertain);
                }
            }
            // A function-local slot masks outer bindings and builtins even before its first assignment or deletion.
            if matches!(step.action, BindingAction::Read | BindingAction::Delete) && is_local_scope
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
            scope = self.declarations.redirected(
                source.lexical,
                self.lexical.scope_at(source.lexical, scope),
                name,
            );
        }
        if uncertain {
            return FlowReadState::Uncertain;
        }
        match self.names.builtin_of(source.names, name) {
            BuiltinVersion::Introduced(since) if model.candidates.is_empty() => {
                FlowReadState::Builtin(since)
            }
            BuiltinVersion::Introduced(since) => FlowReadState::DeclarationOrBuiltin(since),
            BuiltinVersion::NotBuiltin => classified(model.candidates.len(), true, imported),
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
            scope: self
                .declarations
                .binding_scope(source.lexical, tree, reference, name),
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
            region <= inner && inner < self.lexical.subtree_end_of(tree, region)
        };
        let mut at = reference;
        let mut uncertain = false;
        loop {
            let handler = self.lexical.entry(&source.lexical.class, at) == NodeClass::ExceptHandler;
            let widens = (handler || self.repeats(source, reference, at) == RegionRepeat::Repeats)
                && !(state == FlowReadState::Unique
                    && model
                        .candidates
                        .iter()
                        .all(|candidate| within(candidate.binding, at)));
            if widens {
                let protected = if handler {
                    self.lexical
                        .node_at(source.tree, self.lexical.parent_of(tree, at))
                } else {
                    crate::domain::node::types::FoundNode::Absent
                };
                for mutation in &relevant {
                    if mutation.phase != phase {
                        continue;
                    }
                    let inside = if handler {
                        if let crate::domain::node::types::FoundNode::Present(
                            AnyNodeRef::StmtTry(statement),
                        ) = protected
                        {
                            statement
                                .body
                                .iter()
                                .any(|each| within(mutation.occurrence, self.lexical.id_of(each)))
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
            at = self.lexical.parent_of(tree, at);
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
}
impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: ModelDefinitionsServicePort,
    C: ModelDeclarationsServicePort,
    F: FrameLookupServicePort,
    N: ModelNamesServicePort,
> ListMutationsServicePort for ModelReachingService<I, L, D, C, F, N>
{
    fn list_mutations(&self, model: &mut ReachModel, source: FlowSource<'_, '_, '_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Preserve the published replay identity of the previously separate pass.
            stringify!(MutationBuilder.list_mutations)
        )));
        for step in &source.schedule.steps {
            if !matches!(
                step.action,
                BindingAction::Bind | BindingAction::Delete | BindingAction::Cleanup
            ) {
                continue;
            }
            let Some(key) = self.mutated(source, step.occurrence) else {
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
