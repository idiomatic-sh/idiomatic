//! The `definitions` service of the model: bound whole-file pass and read operations.
use super::constants::NO_DEFINITION;
use super::interface::{
    BuildDefinitionsServicePort, DefinitionRulesServicePort, ModelDefinitionsServicePort,
};
use super::types::{
    BuiltDefinition, DefinitionCode, DefinitionModel, DefinitionRange, DefinitionWord,
    FoundDefinition, NameDefinition, ParameterPlacement, PlacedParameter, Routing,
};
use crate::domain::model_declarations::interface::{
    BindingScopesServicePort, ModelDeclarationsServicePort,
};
use crate::domain::model_lexical::constants::{MODULE, NO_NODE, WILDCARD};
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{
    LexicalModel, NameUse, NamespaceKey, NodeClass, ScopeRedirect, TypedTree,
};
use crate::domain::model_names::constants::{NO_NAME, UNKNOWN_NAME};
use crate::domain::model_names::interface::FindNameServicePort;
use crate::domain::model_names::types::{FoundName, NameCode, NameTable};
use crate::domain::node::types::FoundNode;
use crate::domain::syntax::constants::DOT;
use ruff_python_ast::{Alias, AnyNodeRef, Identifier, ParameterWithDefault};
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::DeclarationKind;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;

/// Worker-bound definitions operations.
#[derive(Clone, Debug)]
pub(super) struct ModelDefinitionsService<I, L, C, N> {
    /// Read syntax positions and lexical scopes.
    lexical: L,
    /// File spelling lookup.
    names: N,
    /// Follow global and nonlocal declarations.
    declarations: C,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    C: ModelDeclarationsServicePort,
    N: FindNameServicePort,
> ModelDefinitionsService<I, L, C, N>
{
    /// Bind the worker's model readers once.
    pub(super) const fn new(lexical: L, declarations: C, names: N, instruments: I) -> Self {
        Self {
            lexical,
            names,
            declarations,
            instruments,
        }
    }

    /// The scope whose block binds the definition `definition` before any `global` or `nonlocal`: a parameter's and a type
    /// parameter's is their owner.
    fn written_in(
        &self,
        model: &LexicalModel,
        tree: TypedTree<'_, '_>,
        definition: &NameDefinition,
    ) -> Position {
        if matches!(
            definition.kind,
            DeclarationKind::Parameter | DeclarationKind::TypeParameter
        ) {
            definition.owner
        } else {
            self.declarations.lexical_scope(model, tree, definition.at)
        }
    }

    /// The function the `nonlocal` name `name` of the scope `scope` is bound in: the nearest enclosing function whose block binds
    /// the name, passing through a function that declares it `nonlocal` too; none when a function declares it `global` first or
    /// none binds it (the parser's error).
    fn nonlocal_target(
        &self,
        model: &LexicalModel,
        definitions: &DefinitionModel,
        tree: TypedTree<'_, '_>,
        scope: Position,
        name: NameCode,
    ) -> Option<Position> {
        let mut around = self.declarations.function_around(model, scope);
        while around != MODULE {
            match self.declarations.redirect_of(model, around, name) {
                crate::domain::model_lexical::types::RedirectTarget::Redirected(
                    ScopeRedirect::Global,
                ) => return None,
                crate::domain::model_lexical::types::RedirectTarget::Unredirected
                    if self
                        .definitions_of(definitions, around, name)
                        .iter()
                        .any(|code| {
                            definitions
                                .all
                                .get(usize::from(*code))
                                .is_some_and(|found| self.written_in(model, tree, found) == around)
                        }) =>
                {
                    return Some(around);
                }
                crate::domain::model_lexical::types::RedirectTarget::Redirected(
                    ScopeRedirect::Nonlocal,
                )
                | crate::domain::model_lexical::types::RedirectTarget::Unredirected => {}
            }
            around = self.declarations.function_around(model, around);
        }
        None
    }
}

impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    C: ModelDeclarationsServicePort,
    N: FindNameServicePort,
> ModelDefinitionsServicePort for ModelDefinitionsService<I, L, C, N>
{
    type Pass<
        Lex: ModelLexicalServicePort + Clone + Send + Sync,
        B: BindingScopesServicePort + Clone + Send + Sync,
        Names: FindNameServicePort + Clone + Send + Sync,
        Kit: Instruments,
    > = ModelDefinitionsService<Kit, Lex, B, Names>;

    fn definition_of<'a>(&self, model: &'a DefinitionModel, at: Position) -> FoundDefinition<'a> {
        let Some(code) = model
            .of_node
            .get(usize::from(self.lexical.index_of(at)))
            .copied()
        else {
            return FoundDefinition::Undefined;
        };
        FoundDefinition::from(model.all.get(usize::from(code)))
    }

    fn routed(
        &self,
        model: &mut LexicalModel,
        definitions: &DefinitionModel,
        tree: TypedTree<'_, '_>,
    ) -> Routing {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModelDefinitionsService.routed)
            )),
            || {
                let mut moved = Vec::new();
                for (key, redirect) in &model.declared {
                    if *redirect != ScopeRedirect::Nonlocal {
                        continue;
                    }
                    if let Some(target) =
                        self.nonlocal_target(model, definitions, tree, key.scope, key.name)
                        && target != self.declarations.function_around(model, key.scope)
                    {
                        moved.push((*key, target));
                    }
                }
                if moved.is_empty() {
                    return Routing::Kept;
                }
                model.targets.extend(moved);
                for number in 0..model.hazards.len() {
                    let Some(hazard) = model.hazards.get(number).copied() else {
                        continue;
                    };
                    if hazard.name != NO_NAME {
                        let scope =
                            self.declarations
                                .binding_scope(model, tree, hazard.at, hazard.name);
                        if let Some(slot) = model.hazards.get_mut(number) {
                            slot.scope = scope;
                        }
                    }
                }
                Routing::Moved
            },
        )
    }

    fn definitions_of<'a>(
        &self,
        model: &'a DefinitionModel,
        owner: Position,
        name: NameCode,
    ) -> &'a [DefinitionCode] {
        // A name can be interned elsewhere without a definition in this namespace.
        let Some(range) = model.index.get(&NamespaceKey { scope: owner, name }) else {
            return &[];
        };
        // A truncated range must never expose a neighbouring name's definitions.
        model
            .sorted
            .get(usize::from(range.start)..usize::from(range.end))
            .unwrap_or(&[])
    }

    fn place_of(&self, model: &DefinitionModel, code: DefinitionCode) -> Position {
        model
            .all
            .get(usize::from(code))
            .map_or(NO_NODE, |definition| definition.at)
    }
}

impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: BindingScopesServicePort,
    N: FindNameServicePort,
> DefinitionRulesServicePort for ModelDefinitionsService<I, L, D, N>
{
    /// A definition named by the identifier `identifier`, owned by the namespace the node `at` binds in.
    fn named(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        identifier: &Identifier,
        kind: DeclarationKind,
        word: DefinitionWord,
    ) -> NameDefinition {
        let place = self.lexical.id_of(identifier);
        let name = self.lexical.name_of(lexical, place);
        NameDefinition {
            at,
            name,
            owner: self.declarations.binding_scope(lexical, tree, at, name),
            kind,
            word,
            named: self.lexical.span_of(tree, place),
        }
    }

    /// How the parameter `at` takes its argument, and the callable it belongs to.
    fn placed(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
    ) -> ParameterPlacement {
        let holder = self.lexical.parent_of(tree, at);
        let element =
            if self.lexical.entry(&lexical.class, holder) == NodeClass::ParameterWithDefault {
                holder
            } else {
                at
            };
        let parameters = self.lexical.parent_of(tree, element);
        let FoundNode::Present(AnyNodeRef::Parameters(typed)) =
            self.lexical.node_at(tree, parameters)
        else {
            return ParameterPlacement::NotParameter;
        };
        let is = |parameter: &ParameterWithDefault| self.lexical.id_of(parameter) == element;
        let word = if typed.posonlyargs.iter().any(is) {
            DefinitionWord::PositionalOnly
        } else if typed.args.iter().any(is) {
            DefinitionWord::PositionalOrKeyword
        } else if typed.kwonlyargs.iter().any(is) {
            DefinitionWord::KeywordOnly
        } else if typed
            .vararg
            .as_deref()
            .is_some_and(|parameter| self.lexical.id_of(parameter) == element)
        {
            DefinitionWord::VarPositional
        } else if typed
            .kwarg
            .as_deref()
            .is_some_and(|parameter| self.lexical.id_of(parameter) == element)
        {
            DefinitionWord::VarKeyword
        } else {
            return ParameterPlacement::NotParameter;
        };
        ParameterPlacement::Placed(PlacedParameter {
            word,
            callable: self.lexical.parent_of(tree, parameters),
        })
    }

    /// The definition a type parameter makes: its owner is the definition the parameters belong to.
    fn type_parameter(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        identifier: &Identifier,
        word: DefinitionWord,
    ) -> NameDefinition {
        let place = self.lexical.id_of(identifier);
        NameDefinition {
            at,
            name: self.lexical.name_of(lexical, place),
            owner: self
                .lexical
                .parent_of(tree, self.lexical.parent_of(tree, at)),
            kind: DeclarationKind::TypeParameter,
            word,
            named: self.lexical.span_of(tree, place),
        }
    }

    /// The definition an imported name makes: `import a.b` binds `a`, an `as` binds its name, `*` binds names unknown here.
    fn imported(
        &self,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
        at: Position,
        alias: &Alias,
    ) -> BuiltDefinition {
        let from = self
            .lexical
            .entry(&lexical.class, self.lexical.parent_of(tree, at))
            == NodeClass::ImportFrom;
        let word = if from {
            DefinitionWord::FromImport
        } else {
            DefinitionWord::Import
        };
        let written = alias.name.as_str();
        let start = Offset::from(alias.name.range.start().to_u32());
        let (name, span) = if written == <&str>::from(WILDCARD) {
            (
                UNKNOWN_NAME,
                ByteSpan {
                    start,
                    end: Offset::from(alias.name.range.end().to_u32()),
                },
            )
        } else if let Some(renamed) = &alias.asname {
            let place = self.lexical.id_of(renamed);
            (
                self.lexical.name_of(lexical, place),
                self.lexical.span_of(tree, place),
            )
        } else {
            let head = written.split(DOT).next().unwrap_or_default();
            let length = u32::try_from(head.len()).unwrap_or(u32::MAX);
            let FoundName::Code(code) = self.names.find(names, NameText::from(head)) else {
                return BuiltDefinition::Undefined;
            };
            (
                code,
                ByteSpan {
                    start,
                    end: Offset::from(u32::from(start).saturating_add(length)),
                },
            )
        };
        BuiltDefinition::Defined(NameDefinition {
            at,
            name,
            owner: self.declarations.binding_scope(lexical, tree, at, name),
            kind: DeclarationKind::Import,
            word,
            named: span,
        })
    }

    /// The definition made by a pattern capture or PEP 695 type parameter node, when `node` is one.
    fn pattern_or_type_param_definition(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        node: AnyNodeRef<'_>,
    ) -> BuiltDefinition {
        if let AnyNodeRef::PatternMatchAs(pattern) = node {
            let Some(name) = pattern.name.as_ref() else {
                return BuiltDefinition::Undefined;
            };
            BuiltDefinition::Defined(self.named(
                lexical,
                tree,
                at,
                name,
                DeclarationKind::Variable,
                DefinitionWord::Pattern,
            ))
        } else if let AnyNodeRef::PatternMatchStar(pattern) = node {
            let Some(name) = pattern.name.as_ref() else {
                return BuiltDefinition::Undefined;
            };
            BuiltDefinition::Defined(self.named(
                lexical,
                tree,
                at,
                name,
                DeclarationKind::Variable,
                DefinitionWord::Pattern,
            ))
        } else if let AnyNodeRef::PatternMatchMapping(pattern) = node {
            let Some(rest) = pattern.rest.as_ref() else {
                return BuiltDefinition::Undefined;
            };
            BuiltDefinition::Defined(self.named(
                lexical,
                tree,
                at,
                rest,
                DeclarationKind::Variable,
                DefinitionWord::Pattern,
            ))
        } else if let AnyNodeRef::TypeParamTypeVar(typed) = node {
            BuiltDefinition::Defined(self.type_parameter(
                lexical,
                tree,
                at,
                &typed.name,
                DefinitionWord::TypeVar,
            ))
        } else if let AnyNodeRef::TypeParamTypeVarTuple(typed) = node {
            BuiltDefinition::Defined(self.type_parameter(
                lexical,
                tree,
                at,
                &typed.name,
                DefinitionWord::TypeVarTuple,
            ))
        } else if let AnyNodeRef::TypeParamParamSpec(typed) = node {
            BuiltDefinition::Defined(self.type_parameter(
                lexical,
                tree,
                at,
                &typed.name,
                DefinitionWord::ParamSpec,
            ))
        } else {
            BuiltDefinition::Undefined
        }
    }

    /// The definition the node `at` makes, when it makes one.
    fn definition(
        &self,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
        at: Position,
    ) -> BuiltDefinition {
        let FoundNode::Present(node) = self.lexical.node_at(tree, at) else {
            return BuiltDefinition::Undefined;
        };
        if let AnyNodeRef::StmtFunctionDef(function) = node {
            let method = self
                .lexical
                .entry(&lexical.class, self.lexical.scope_at(lexical, at))
                == NodeClass::ClassDef;
            let (kind, word) = match (method, function.is_async) {
                (true, true) => (DeclarationKind::Method, DefinitionWord::AsyncMethod),
                (true, false) => (DeclarationKind::Method, DefinitionWord::Method),
                (false, true) => (DeclarationKind::Function, DefinitionWord::AsyncFunction),
                (false, false) => (DeclarationKind::Function, DefinitionWord::Function),
            };
            BuiltDefinition::Defined(self.named(lexical, tree, at, &function.name, kind, word))
        } else if let AnyNodeRef::StmtClassDef(class) = node {
            BuiltDefinition::Defined(self.named(
                lexical,
                tree,
                at,
                &class.name,
                DeclarationKind::Class,
                DefinitionWord::Class,
            ))
        } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = node {
            let Some(name) = handler.name.as_ref() else {
                return BuiltDefinition::Undefined;
            };
            BuiltDefinition::Defined(self.named(
                lexical,
                tree,
                at,
                name,
                DeclarationKind::Variable,
                DefinitionWord::Exception,
            ))
        } else if let AnyNodeRef::Alias(alias) = node {
            self.imported(lexical, names, tree, at, alias)
        } else if matches!(node, AnyNodeRef::ExprName(_)) {
            if self.lexical.entry(&lexical.usage, at) != NameUse::Store {
                return BuiltDefinition::Undefined;
            }
            let name = self.lexical.name_of(lexical, at);
            let parent = self.lexical.parent_of(tree, at);
            let alias = self.lexical.entry(&lexical.class, parent) == NodeClass::TypeAlias
                && u32::from(parent).saturating_add(1) == u32::from(at);
            let (kind, word) = if alias {
                (DeclarationKind::TypeAlias, DefinitionWord::TypeAlias)
            } else {
                (DeclarationKind::Variable, DefinitionWord::Variable)
            };
            BuiltDefinition::Defined(NameDefinition {
                at,
                name,
                owner: self.declarations.binding_scope(lexical, tree, at, name),
                kind,
                word,
                named: self.lexical.span_of(tree, at),
            })
        } else if let AnyNodeRef::Parameter(parameter) = node {
            let ParameterPlacement::Placed(PlacedParameter { word, callable }) =
                self.placed(lexical, tree, at)
            else {
                return BuiltDefinition::Undefined;
            };
            let place = self.lexical.id_of(&parameter.name);
            BuiltDefinition::Defined(NameDefinition {
                at,
                name: self.lexical.name_of(lexical, place),
                owner: callable,
                kind: DeclarationKind::Parameter,
                word,
                named: self.lexical.span_of(tree, place),
            })
        } else {
            self.pattern_or_type_param_definition(lexical, tree, at, node)
        }
    }
}
impl<
    I: Instruments,
    L: ModelLexicalServicePort,
    D: BindingScopesServicePort,
    N: FindNameServicePort,
> BuildDefinitionsServicePort for ModelDefinitionsService<I, L, D, N>
{
    fn build(
        &self,
        model: &mut DefinitionModel,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DefinitionsBuilder.build)
        )));
        model.all.clear();
        model.of_node.clear();
        model.sorted.clear();
        model.index.clear();
        let count = lexical.class.len();
        model.of_node.resize(count, NO_DEFINITION);
        for at in &lexical.binders {
            if let BuiltDefinition::Defined(found) = self.definition(lexical, names, tree, *at) {
                let code = DefinitionCode(u32::try_from(model.all.len()).unwrap_or(u32::MAX));
                if let Some(slot) = model
                    .of_node
                    .get_mut(usize::from(self.lexical.index_of(*at)))
                {
                    *slot = code;
                }
                model.all.push(found);
            }
        }
        model
            .sorted
            .extend((0..u32::try_from(model.all.len()).unwrap_or(u32::MAX)).map(DefinitionCode));
        let all = &model.all;
        model.sorted.sort_unstable_by_key(|code| {
            all.get(usize::from(*code))
                .map(|definition| (definition.owner, definition.name, definition.at))
        });
        let mut start = 0;
        while let Some(first) = model
            .sorted
            .get(start)
            .and_then(|code| model.all.get(usize::from(*code)))
        {
            let key = NamespaceKey {
                scope: first.owner,
                name: first.name,
            };
            let mut end = start.saturating_add(1);
            while model
                .sorted
                .get(end)
                .and_then(|code| model.all.get(usize::from(*code)))
                .is_some_and(|next| next.owner == key.scope && next.name == key.name)
            {
                end = end.saturating_add(1);
            }
            let _: Option<DefinitionRange> = model.index.insert(
                key,
                DefinitionRange {
                    start: Count::from(start),
                    end: Count::from(end),
                },
            );
            start = end;
        }
        self.instruments.leave(mark, &[]);
    }
}
impl<I, L, B, N> From<(L, B, N, I)> for ModelDefinitionsService<I, L, B, N> {
    fn from((lexical, declarations, names, instruments): (L, B, N, I)) -> Self {
        Self {
            lexical,
            names,
            declarations,
            instruments,
        }
    }
}
