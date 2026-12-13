//! The `declarations` service of the model: bound whole-file pass and read operations. A `global` or a `nonlocal`
//! routes the bindings of a name to another namespace; a deletion leaves the origin of its name unproven after it.

use super::interface::{BindingScopes, ModelDeclarations};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexical;

use crate::domain::model_lexical::types::{
    LexicalModel, NameHazard, NamespaceKey, NodeClass, ScopeForm, ScopeRedirect, TypedTree,
};
use crate::domain::model_names::types::NameCode;
use ryo_language::Position;

/// Lookup policies shared by the declarations pass and its readers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModelDeclarationsService<L, I> {
    /// Provider-selected lexical for this pass.
    lexical: L,
    /// Provider-selected instruments for this pass.
    instruments: I,
}
impl<L: ModelLexical + Clone, I: ryo_language::Instruments> ModelDeclarationsService<L, I> {
    /// Bind the lookup policies and worker kit at the provider root.
    #[must_use = "returns the selected model service"]
    pub(crate) const fn new(lexical: L, instruments: I) -> Self {
        Self {
            lexical,
            instruments,
        }
    }
}

impl<L: ModelLexical + Clone, I: ryo_language::Instruments> ModelDeclarations
    for ModelDeclarationsService<L, I>
{
    type Builder = super::types::DeclarationsBuilder<I, L, Self>;
    fn into_pass(self) -> Self::Builder {
        super::types::DeclarationsBuilder {
            lexical: self.lexical.clone(),
            instruments: self.instruments.clone(),
            declarations: self,
        }
    }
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
                Some(ScopeForm::Comprehension | ScopeForm::Generator)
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

    fn redirect_of(
        &self,
        model: &LexicalModel,
        scope: Position,
        name: NameCode,
    ) -> Option<ScopeRedirect> {
        if model.declared.is_empty() {
            return None;
        }
        model.declared.get(&NamespaceKey { scope, name }).copied()
    }

    fn redirected(&self, model: &LexicalModel, scope: Position, name: NameCode) -> Position {
        match self.redirect_of(model, scope, name) {
            Some(ScopeRedirect::Global) => MODULE,
            Some(ScopeRedirect::Nonlocal) => model
                .targets
                .get(&NamespaceKey { scope, name })
                .copied()
                .unwrap_or_else(|| self.function_around(model, scope)),
            None => scope,
        }
    }
}

impl<I: ryo_language::Instruments, L: ModelLexical, C: BindingScopes>
    super::interface::BuildDeclarations for super::types::DeclarationsBuilder<I, L, C>
{
    fn build(&self, model: &mut LexicalModel, tree: TypedTree<'_, '_>) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DeclarationsBuilder.build)
            )));
        for number in 1..u32::try_from(usize::from(model.nodes)).unwrap_or(u32::MAX) {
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
            let scope = self.declarations.binding_scope(model, tree, at, name);
            model.hazards.push(NameHazard { scope, at, name });
        }
        model.hazards.sort_unstable_by_key(|hazard| hazard.at);
        self.instruments.leave(mark, &[]);
    }
}

impl<L: ModelLexical + Clone, I: ryo_language::Instruments> BindingScopes
    for ModelDeclarationsService<L, I>
{
    fn binding_scope(
        &self,
        model: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
    ) -> Position {
        self.redirected(model, self.lexical_scope(model, tree, at), name)
    }
}
