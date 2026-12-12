//! The `definitions` service of the model: free functions named by verb, with no IO and no ports.

use super::constants::NO_DEFINITION;
use super::interface::ModelDefinitions;
use super::types::{
    DefinitionCode, DefinitionModel, DefinitionRange, DefinitionWord, NameDefinition,
    PlacedParameter, Routing,
};
use crate::domain::model_declarations::interface::ModelDeclarations as _;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_lexical::constants::{MODULE, NO_NODE, WILDCARD};
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::syntax::constants::DOT;

use crate::domain::model_lexical::types::{
    LexicalModel, NameUse, NamespaceKey, NodeClass, ScopeRedirect, TypedTree,
};
use crate::domain::model_names::constants::{NO_NAME, UNKNOWN_NAME};

use crate::domain::model_names::types::{NameCode, NameTable};
use ruff_python_ast::{AnyNodeRef, Identifier, ParameterWithDefault};
use ryo_language::{ByteSpan, Count, DeclarationKind, NameText, Offset, Position};

/// The bytes of the node `at`.
fn span_at(tree: TypedTree<'_, '_>, at: Position) -> ByteSpan {
    ModelLexicalService.span_of(tree, at)
}

/// A definition named by the identifier `identifier`, owned by the namespace the node `at` binds in.
fn named(
    lexical: &LexicalModel,
    tree: TypedTree<'_, '_>,
    at: Position,
    identifier: &Identifier,
    kind: DeclarationKind,
    word: DefinitionWord,
) -> NameDefinition {
    let place = ModelLexicalService.id_of(identifier);
    let name = ModelLexicalService.name_of(lexical, place);
    NameDefinition {
        at,
        name,
        owner: ModelDeclarationsService.binding_scope(lexical, tree, at, name),
        kind,
        word,
        named: span_at(tree, place),
    }
}

/// How the parameter `at` takes its argument, and the callable it belongs to.
fn placed(
    lexical: &LexicalModel,
    tree: TypedTree<'_, '_>,
    at: Position,
) -> Option<PlacedParameter> {
    let holder = ModelLexicalService.parent_of(tree, at);
    let element =
        if ModelLexicalService.entry(&lexical.class, holder) == NodeClass::ParameterWithDefault {
            holder
        } else {
            at
        };
    let parameters = ModelLexicalService.parent_of(tree, element);
    let Some(AnyNodeRef::Parameters(typed)) = ModelLexicalService.node_at(tree, parameters) else {
        return None;
    };
    let is = |parameter: &ParameterWithDefault| ModelLexicalService.id_of(parameter) == element;
    let word = if typed.posonlyargs.iter().any(is) {
        DefinitionWord::PositionalOnly
    } else if typed.args.iter().any(is) {
        DefinitionWord::PositionalOrKeyword
    } else if typed.kwonlyargs.iter().any(is) {
        DefinitionWord::KeywordOnly
    } else if typed
        .vararg
        .as_deref()
        .is_some_and(|parameter| ModelLexicalService.id_of(parameter) == element)
    {
        DefinitionWord::VarPositional
    } else if typed
        .kwarg
        .as_deref()
        .is_some_and(|parameter| ModelLexicalService.id_of(parameter) == element)
    {
        DefinitionWord::VarKeyword
    } else {
        return None;
    };
    Some(PlacedParameter {
        word,
        callable: ModelLexicalService.parent_of(tree, parameters),
    })
}

/// The definition a type parameter makes: its owner is the definition the parameters belong to.
fn type_parameter(
    lexical: &LexicalModel,
    tree: TypedTree<'_, '_>,
    at: Position,
    identifier: &Identifier,
    word: DefinitionWord,
) -> NameDefinition {
    let place = ModelLexicalService.id_of(identifier);
    NameDefinition {
        at,
        name: ModelLexicalService.name_of(lexical, place),
        owner: ModelLexicalService.parent_of(tree, ModelLexicalService.parent_of(tree, at)),
        kind: DeclarationKind::TypeParameter,
        word,
        named: span_at(tree, place),
    }
}

/// The definition an imported name makes: `import a.b` binds `a`, an `as` binds its name, `*` binds names unknown here.
fn imported(
    lexical: &LexicalModel,
    names: &NameTable,
    tree: TypedTree<'_, '_>,
    at: Position,
    alias: &ruff_python_ast::Alias,
) -> Option<NameDefinition> {
    let from = ModelLexicalService.entry(&lexical.class, ModelLexicalService.parent_of(tree, at))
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
        let place = ModelLexicalService.id_of(renamed);
        (
            ModelLexicalService.name_of(lexical, place),
            span_at(tree, place),
        )
    } else {
        let head = written.split(DOT).next().unwrap_or_default();
        let length = u32::try_from(head.len()).unwrap_or(u32::MAX);
        (
            ModelNamesService.find(names, NameText::from(head))?,
            ByteSpan {
                start,
                end: Offset::from(u32::from(start).saturating_add(length)),
            },
        )
    };
    Some(NameDefinition {
        at,
        name,
        owner: ModelDeclarationsService.binding_scope(lexical, tree, at, name),
        kind: DeclarationKind::Import,
        word,
        named: span,
    })
}

/// The definition made by a pattern capture or PEP 695 type parameter node, when `node` is one.
fn pattern_or_type_param_definition(
    lexical: &LexicalModel,
    tree: TypedTree<'_, '_>,
    at: Position,
    node: AnyNodeRef<'_>,
) -> Option<NameDefinition> {
    if let AnyNodeRef::PatternMatchAs(pattern) = node {
        Some(named(
            lexical,
            tree,
            at,
            pattern.name.as_ref()?,
            DeclarationKind::Variable,
            DefinitionWord::Pattern,
        ))
    } else if let AnyNodeRef::PatternMatchStar(pattern) = node {
        Some(named(
            lexical,
            tree,
            at,
            pattern.name.as_ref()?,
            DeclarationKind::Variable,
            DefinitionWord::Pattern,
        ))
    } else if let AnyNodeRef::PatternMatchMapping(pattern) = node {
        Some(named(
            lexical,
            tree,
            at,
            pattern.rest.as_ref()?,
            DeclarationKind::Variable,
            DefinitionWord::Pattern,
        ))
    } else if let AnyNodeRef::TypeParamTypeVar(typed) = node {
        Some(type_parameter(
            lexical,
            tree,
            at,
            &typed.name,
            DefinitionWord::TypeVar,
        ))
    } else if let AnyNodeRef::TypeParamTypeVarTuple(typed) = node {
        Some(type_parameter(
            lexical,
            tree,
            at,
            &typed.name,
            DefinitionWord::TypeVarTuple,
        ))
    } else if let AnyNodeRef::TypeParamParamSpec(typed) = node {
        Some(type_parameter(
            lexical,
            tree,
            at,
            &typed.name,
            DefinitionWord::ParamSpec,
        ))
    } else {
        None
    }
}

/// The definition the node `at` makes, when it makes one.
fn definition(
    lexical: &LexicalModel,
    names: &NameTable,
    tree: TypedTree<'_, '_>,
    at: Position,
) -> Option<NameDefinition> {
    let node = ModelLexicalService.node_at(tree, at)?;
    if let AnyNodeRef::StmtFunctionDef(function) = node {
        let method = ModelLexicalService
            .entry(&lexical.class, ModelLexicalService.scope_at(lexical, at))
            == NodeClass::ClassDef;
        let (kind, word) = match (method, function.is_async) {
            (true, true) => (DeclarationKind::Method, DefinitionWord::AsyncMethod),
            (true, false) => (DeclarationKind::Method, DefinitionWord::Method),
            (false, true) => (DeclarationKind::Function, DefinitionWord::AsyncFunction),
            (false, false) => (DeclarationKind::Function, DefinitionWord::Function),
        };
        Some(named(lexical, tree, at, &function.name, kind, word))
    } else if let AnyNodeRef::StmtClassDef(class) = node {
        Some(named(
            lexical,
            tree,
            at,
            &class.name,
            DeclarationKind::Class,
            DefinitionWord::Class,
        ))
    } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = node {
        Some(named(
            lexical,
            tree,
            at,
            handler.name.as_ref()?,
            DeclarationKind::Variable,
            DefinitionWord::Exception,
        ))
    } else if let AnyNodeRef::Alias(alias) = node {
        imported(lexical, names, tree, at, alias)
    } else if matches!(node, AnyNodeRef::ExprName(_)) {
        if ModelLexicalService.entry(&lexical.usage, at) != NameUse::Store {
            return None;
        }
        let name = ModelLexicalService.name_of(lexical, at);
        let parent = ModelLexicalService.parent_of(tree, at);
        let alias = ModelLexicalService.entry(&lexical.class, parent) == NodeClass::TypeAlias
            && u32::from(parent).saturating_add(1) == u32::from(at);
        let (kind, word) = if alias {
            (DeclarationKind::TypeAlias, DefinitionWord::TypeAlias)
        } else {
            (DeclarationKind::Variable, DefinitionWord::Variable)
        };
        Some(NameDefinition {
            at,
            name,
            owner: ModelDeclarationsService.binding_scope(lexical, tree, at, name),
            kind,
            word,
            named: span_at(tree, at),
        })
    } else if let AnyNodeRef::Parameter(parameter) = node {
        let PlacedParameter { word, callable } = placed(lexical, tree, at)?;
        let place = ModelLexicalService.id_of(&parameter.name);
        Some(NameDefinition {
            at,
            name: ModelLexicalService.name_of(lexical, place),
            owner: callable,
            kind: DeclarationKind::Parameter,
            word,
            named: span_at(tree, place),
        })
    } else {
        pattern_or_type_param_definition(lexical, tree, at, node)
    }
}

/// The scope whose block binds the definition `definition` before any `global` or `nonlocal`: a parameter's and a type
/// parameter's is their owner.
fn written_in(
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
        ModelDeclarationsService.lexical_scope(model, tree, definition.at)
    }
}

/// The function the `nonlocal` name `name` of the scope `scope` is bound in: the nearest enclosing function whose block binds
/// the name, passing through a function that declares it `nonlocal` too; none when a function declares it `global` first or
/// none binds it (the parser's error).
fn nonlocal_target(
    model: &LexicalModel,
    definitions: &DefinitionModel,
    tree: TypedTree<'_, '_>,
    scope: Position,
    name: NameCode,
) -> Option<Position> {
    let mut around = ModelDeclarationsService.function_around(model, scope);
    while around != MODULE {
        match ModelDeclarationsService.redirect_of(model, around, name) {
            Some(ScopeRedirect::Global) => return None,
            None if ModelDefinitionsService
                .definitions_of(definitions, around, name)
                .iter()
                .any(|code| {
                    definitions
                        .all
                        .get(usize::from(*code))
                        .is_some_and(|found| written_in(model, tree, found) == around)
                }) =>
            {
                return Some(around);
            }
            Some(ScopeRedirect::Nonlocal) | None => {}
        }
        around = ModelDeclarationsService.function_around(model, around);
    }
    None
}

/// The `model_definitions` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelDefinitionsService;

impl ModelDefinitions for ModelDefinitionsService {
    type Builder<I: ryo_language::Instruments> = super::types::DefinitionsBuilder<I>;

    fn builder<I>(&self, instruments: I) -> Self::Builder<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::DefinitionsBuilder { instruments }
    }

    fn definition_of<'a>(
        &self,
        model: &'a DefinitionModel,
        at: Position,
    ) -> Option<&'a NameDefinition> {
        let code = model
            .of_node
            .get(usize::from(ModelLexicalService.index_of(at)))
            .copied()?;
        model.all.get(usize::from(code))
    }

    fn routed(
        &self,
        model: &mut LexicalModel,
        definitions: &DefinitionModel,
        tree: TypedTree<'_, '_>,
    ) -> Routing {
        let mut moved = Vec::new();
        for (key, redirect) in &model.declared {
            if *redirect != ScopeRedirect::Nonlocal {
                continue;
            }
            if let Some(target) = nonlocal_target(model, definitions, tree, key.scope, key.name)
                && target != ModelDeclarationsService.function_around(model, key.scope)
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
                    ModelDeclarationsService.binding_scope(model, tree, hazard.at, hazard.name);
                if let Some(slot) = model.hazards.get_mut(number) {
                    slot.scope = scope;
                }
            }
        }
        Routing::Moved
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

impl<I: ryo_language::Instruments> super::interface::BuildDefinitions
    for super::types::DefinitionsBuilder<I>
{
    fn build(
        &self,
        model: &mut DefinitionModel,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
            if let Some(found) = definition(lexical, names, tree, *at) {
                let code = DefinitionCode(u32::try_from(model.all.len()).unwrap_or(u32::MAX));
                if let Some(slot) = model
                    .of_node
                    .get_mut(usize::from(ModelLexicalService.index_of(*at)))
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
