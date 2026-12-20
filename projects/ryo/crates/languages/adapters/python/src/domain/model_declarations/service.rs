//! The `declarations` service of the model: bound whole-file pass and read operations. A `global` or a `nonlocal`
//! routes the bindings of a name to another namespace; a deletion leaves the origin of its name unproven after it.
use super::interface::{
    BindingScopesServicePort, BuildDeclarationsServicePort, ModelDeclarationsServicePort,
};
use ryo_language::TableOrdinal;

use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{
    LexicalModel, NameHazard, NamespaceKey, NodeClass, RedirectTarget, ScopeForm, ScopeOpening,
    ScopeRedirect, TypedTree,
};
use crate::domain::model_names::types::NameCode;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// Worker-bound declarations operations.
#[derive(Clone, Debug)]
pub(super) struct ModelDeclarationsService<I, L, B = ()> {
    /// Lookup bound only for whole-file traversal.
    bindings: B,
    /// Read syntax positions and lexical scopes.
    lexical: L,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<I: Instruments, L: ModelLexicalServicePort> ModelDeclarationsService<I, L> {
    /// Bind the worker's model readers once.
    pub(super) const fn new(lexical: L, instruments: I) -> Self {
        Self {
            lexical,
            bindings: (),
            instruments,
        }
    }
}

impl<I: Instruments, L: ModelLexicalServicePort> ModelDeclarationsServicePort
    for ModelDeclarationsService<I, L>
{
    type Pass<
        Lex: ModelLexicalServicePort + Clone + Send + Sync,
        B: BindingScopesServicePort + Clone + Send + Sync,
        Kit: Instruments,
    > = ModelDeclarationsService<Kit, Lex, B>;

    fn lexical_scope(
        &self,
        model: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
    ) -> Position {
        let mut scope = self.lexical.scope_at(model, at);
        let parent = self.lexical.parent_of(tree, at);
        if self.lexical.entry(&model.class, parent) == NodeClass::NamedExpr
            && u32::from(parent).saturating_add(1) == u32::from(at)
        {
            while matches!(
                self.lexical
                    .scope_form(self.lexical.entry(&model.class, scope)),
                ScopeOpening::Opens(ScopeForm::Comprehension | ScopeForm::Generator)
            ) {
                scope = self.lexical.scope_at(model, scope);
            }
        }
        scope
    }

    fn function_around(&self, model: &LexicalModel, scope: Position) -> Position {
        let mut around = self.lexical.scope_at(model, scope);
        while self.lexical.entry(&model.class, around) != NodeClass::FunctionDef && around != MODULE
        {
            around = self.lexical.scope_at(model, around);
        }
        around
    }

    fn redirect_of(&self, model: &LexicalModel, scope: Position, name: NameCode) -> RedirectTarget {
        if model.declared.is_empty() {
            return RedirectTarget::Unredirected;
        }
        RedirectTarget::from(model.declared.get(&NamespaceKey { scope, name }).copied())
    }

    fn redirected(&self, model: &LexicalModel, scope: Position, name: NameCode) -> Position {
        match self.redirect_of(model, scope, name) {
            RedirectTarget::Redirected(ScopeRedirect::Global) => MODULE,
            RedirectTarget::Redirected(ScopeRedirect::Nonlocal) => model
                .targets
                .get(&NamespaceKey { scope, name })
                .copied()
                .unwrap_or_else(|| self.function_around(model, scope)),
            RedirectTarget::Unredirected => scope,
        }
    }
}

impl<I: Instruments, L: ModelLexicalServicePort, B: BindingScopesServicePort>
    BuildDeclarationsServicePort for ModelDeclarationsService<I, L, B>
{
    fn build(&self, model: &mut LexicalModel, tree: TypedTree<'_, '_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DeclarationsBuilder.build)
        )));
        for number in 1..TableOrdinal::from_index(usize::from(model.nodes)).0 {
            let at = Position::from(number);
            let class = self.lexical.entry(&model.class, at);
            let redirect = if class == NodeClass::Global {
                ScopeRedirect::Global
            } else if class == NodeClass::Nonlocal {
                ScopeRedirect::Nonlocal
            } else {
                continue;
            };
            let scope = self.lexical.scope_at(model, at);
            let end = self.lexical.subtree_end_of(tree, at);
            let mut child = Position::from(number.saturating_add(1));
            while child < end {
                if self.lexical.entry(&model.class, child) == NodeClass::Identifier {
                    let key = NamespaceKey {
                        scope,
                        name: self.lexical.name_of(model, child),
                    };
                    let _: &mut ScopeRedirect = model.declared.entry(key).or_insert(redirect);
                }
                child = self.lexical.subtree_end_of(tree, child);
            }
        }

        for number in 0..model.deleted.len() {
            let Some(at) = model.deleted.get(number).copied() else {
                continue;
            };
            let name = self.lexical.name_of(model, at);
            let scope = self.bindings.binding_scope(model, tree, at, name);
            model.hazards.push(NameHazard { scope, at, name });
        }
        model.hazards.sort_unstable_by_key(|hazard| hazard.at);
        self.instruments.leave(mark, &[]);
    }
}

impl<I: Instruments, L: ModelLexicalServicePort> BindingScopesServicePort
    for ModelDeclarationsService<I, L>
{
    fn binding_scope(
        &self,
        model: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
    ) -> Position {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModelDeclarationsService.binding_scope)
            )),
            || self.redirected(model, self.lexical_scope(model, tree, at), name),
        )
    }
}
impl<I, L, B> From<(L, B, I)> for ModelDeclarationsService<I, L, B> {
    fn from((lexical, bindings, instruments): (L, B, I)) -> Self {
        Self {
            bindings,
            lexical,
            instruments,
        }
    }
}
