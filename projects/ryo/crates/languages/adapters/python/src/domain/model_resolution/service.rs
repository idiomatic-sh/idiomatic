//! The `resolution` service of the model: bound whole-file pass and read operations.
//!
//! `resolved_at` and what reads it (the `resolves` and `qualified-name` relations) give each name that is read ONE definition,
//! by a static rule: the last definition of the name before the read in source order, in the nearest namespace the read can
//! see, or the first one when that namespace is a function's, a lambda's or a comprehension's and none comes before. It is not
//! the set of definitions that can reach the read: `if c: import a as m / else: import b as m / m.f()` answers the second
//! import alone. The reaching definitions are the flow part's (`binding-read`, `binding-use`). The two relations keep this
//! meaning; whether they become the reaching set, with the selection in the rule pack, is the product owner's open decision.

use super::interface::{ModelResolutionServicePort, ResolveName};
use super::types::{Bound, OriginProof, ResolutionModel};
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;

use crate::domain::model_definitions::types::DefinitionModel;
use crate::domain::model_lexical::constants::{MODULE, NO_NODE};

use crate::domain::model_lexical::types::{LexicalModel, NameUse, NodeClass, ScopeForm, TypedTree};
use crate::domain::model_names::constants::NO_NAME;

use crate::domain::model_names::types::{NameCode, NameTable};
use ryo_language::Position;

/// Worker-bound resolution operations.
#[derive(Clone, Debug)]
pub(crate) struct ModelResolutionService<I, L, C, D, N> {
    /// Read syntax positions and lexical scopes.
    lexical: L,
    /// Follow global and nonlocal declarations.
    declarations: C,
    /// Look up the definitions indexed for a namespace.
    definitions: D,
    /// Recognize builtin names.
    names: N,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    I: ryo_language::Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
    D: ModelDefinitionsServicePort,
    N: ModelNames,
> ModelResolutionService<I, L, C, D, N>
{
    /// Bind the worker's model readers once.
    pub(super) const fn new(
        lexical: L,
        declarations: C,
        definitions: D,
        names: N,
        instruments: I,
    ) -> Self {
        Self {
            lexical,
            declarations,
            definitions,
            names,
            instruments,
        }
    }

    /// Whether the definition `binding` is in effect at `occurrence`: an assignment's value is evaluated before its targets are
    /// bound, and a definition's own decorators, defaults and bases before its name.
    fn bound(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        binding: Position,
        occurrence: Position,
    ) -> Bound {
        let mut above = binding;
        loop {
            let class = self.lexical.entry(&lexical.class, above);
            let evaluating = matches!(
                class,
                NodeClass::Assign | NodeClass::AnnAssign | NodeClass::NamedExpr
            ) || (above == binding
                && matches!(class, NodeClass::FunctionDef | NodeClass::ClassDef));
            if evaluating {
                return if occurrence >= self.lexical.subtree_end_of(tree, above)
                    || occurrence < above
                {
                    Bound::Yes
                } else {
                    Bound::NotYet
                };
            }
            if matches!(
                class,
                NodeClass::Module
                    | NodeClass::FunctionDef
                    | NodeClass::ClassDef
                    | NodeClass::Lambda
            ) || above == MODULE
            {
                return Bound::Yes;
            }
            above = self.lexical.parent_of(tree, above);
        }
    }
}

impl<
    I: ryo_language::Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
    D: ModelDefinitionsServicePort,
    N: ModelNames,
> ModelResolutionServicePort for ModelResolutionService<I, L, C, D, N>
{
    type Builder<K: ryo_language::Instruments, X: ModelLexical, T: ResolveName> =
        super::types::ResolutionBuilder<K, X, T>;

    fn resolved_at(&self, model: &ResolutionModel, at: Position) -> Option<Position> {
        model
            .resolved
            .get(usize::from(self.lexical.index_of(at)))
            .copied()
            .filter(|found| *found != NO_NODE)
    }

    fn proof_of(
        &self,
        model: &DefinitionModel,
        lexical: &LexicalModel,
        names: &NameTable,
        at: Position,
        name: NameCode,
        binding: Option<Position>,
    ) -> OriginProof {
        if lexical.hazards.is_empty() {
            return OriginProof::Proven;
        }
        let owner = binding.and_then(|found| {
            self.definitions
                .definition_of(model, found)
                .map(|definition| definition.owner)
        });
        let builtin = self.names.builtin_of(names, name).is_some();
        let initial = self.lexical.scope_at(lexical, at);
        let mut scope = initial;
        let mut deferred = false;
        loop {
            let form = self
                .lexical
                .scope_form(self.lexical.entry(&lexical.class, scope));
            if scope == initial || form != Some(ScopeForm::Class) {
                for hazard in &lexical.hazards {
                    if hazard.scope != scope || !(deferred || hazard.at < at) {
                        continue;
                    }
                    let unproven = if hazard.name == NO_NAME {
                        binding.is_none() && !builtin
                    } else {
                        hazard.name == name && binding.is_none_or(|found| hazard.at > found)
                    };
                    if unproven {
                        return OriginProof::Unproven;
                    }
                }
            }
            if owner == Some(scope) || scope == MODULE {
                return OriginProof::Proven;
            }
            if matches!(
                form,
                Some(ScopeForm::Function | ScopeForm::Lambda | ScopeForm::Generator)
            ) {
                deferred = true;
            }
            scope = self.lexical.scope_at(lexical, scope);
        }
    }
}

impl<I: ryo_language::Instruments, L: ModelLexical, R: ResolveName>
    super::interface::BuildResolution for super::types::ResolutionBuilder<I, L, R>
{
    fn build(
        &self,
        model: &mut ResolutionModel,
        definitions: &DefinitionModel,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ResolutionBuilder.build)
            )));
        model.resolved.clear();
        let count = lexical.class.len();
        model.resolved.resize(count, NO_NODE);
        for number in 0..u32::try_from(count).unwrap_or(u32::MAX) {
            let at = Position::from(number);
            if self.lexical.entry(&lexical.class, at) == NodeClass::Name
                && self.lexical.entry(&lexical.usage, at) == NameUse::Load
            {
                let found = self.resolution.resolve(
                    definitions,
                    lexical,
                    tree,
                    at,
                    self.lexical.name_of(lexical, at),
                );
                if let Some(slot) = model
                    .resolved
                    .get_mut(usize::from(self.lexical.index_of(at)))
                {
                    *slot = found.unwrap_or(NO_NODE);
                }
            }
        }
        self.instruments.leave(mark, &[]);
    }
}

impl<
    I: ryo_language::Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
    D: ModelDefinitionsServicePort,
    N: ModelNames,
> ResolveName for ModelResolutionService<I, L, C, D, N>
{
    fn resolve(
        &self,
        model: &DefinitionModel,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
    ) -> Option<Position> {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModelResolutionService.resolve)
            )),
            || {
                let initial = self.lexical.scope_at(lexical, at);
                let mut scope = initial;
                let mut delayed = false;
                loop {
                    let lookup = self.declarations.redirected(lexical, scope, name);
                    let scope_runs_later = matches!(
                        self.lexical
                            .scope_form(self.lexical.entry(&lexical.class, scope)),
                        Some(ScopeForm::Function | ScopeForm::Lambda | ScopeForm::Generator)
                    );
                    delayed |= lookup != scope && scope_runs_later;
                    let form = self
                        .lexical
                        .scope_form(self.lexical.entry(&lexical.class, lookup));
                    if form != Some(ScopeForm::Class) || scope == initial {
                        let range = self.definitions.definitions_of(model, lookup, name);
                        let local = matches!(
                            form,
                            Some(
                                ScopeForm::Function
                                    | ScopeForm::Lambda
                                    | ScopeForm::Comprehension
                                    | ScopeForm::Generator
                            )
                        );
                        let before = if delayed {
                            range.len()
                        } else {
                            range.partition_point(|code| {
                                self.definitions.place_of(model, *code) < at
                            })
                        };
                        let found =
                            range
                                .get(..before)
                                .unwrap_or_default()
                                .iter()
                                .rev()
                                .find(|code| {
                                    delayed
                                        || local
                                        || self.bound(
                                            lexical,
                                            tree,
                                            self.definitions.place_of(model, **code),
                                            at,
                                        ) == Bound::Yes
                                });
                        if let Some(code) = found {
                            return Some(self.definitions.place_of(model, *code));
                        }
                        if local && let Some(first) = range.first() {
                            return Some(self.definitions.place_of(model, *first));
                        }
                    }
                    delayed |= scope_runs_later;
                    if lookup == MODULE {
                        return None;
                    }
                    scope = self.lexical.scope_at(lexical, scope);
                }
            },
        )
    }
}
