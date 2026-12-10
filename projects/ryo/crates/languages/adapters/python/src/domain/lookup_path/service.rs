//! The lookup path: for each read or deletion, the namespaces Python looks the name up in, nearest first (Language Reference
//! 4.2.2, 7.12; PEP 695). Only the path is stated: which event of the name is in effect in a namespace is the reader's lookup
//! over binding-event, at the instant and under the rules the reader chooses.
//!
//! The path is walked over each of the two readings of a file: `paths` over today's parse, for the readers, and `stepped`
//! over the semantic model, for the walk's fillers. The walk's contract holds the two to the same rows.
use super::interface::LookupPath;
use crate::domain::model_declarations::interface::ModelDeclarations as _;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_definitions::interface::ModelDefinitions as _;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_flow::types::{FlowContext, FlowRead};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::{NodeClass, ScopeRedirect};
use crate::domain::model_view::types::ModelRead;
use ruff_python_ast::{AnyNodeRef, TypeParam};
use ryo_language::{Integer, Position};

/// The type parameters the definition `owner` declares: a function's, a class's or a type alias's; none for any other node. A
/// definition that declares one has an annotation scope between itself and its own namespace.
fn type_parameters(read: ModelRead<'_>, owner: Position) -> &[TypeParam] {
    if !matches!(
        ModelLexicalService.entry(&read.model.lexical.class, owner),
        NodeClass::FunctionDef | NodeClass::ClassDef | NodeClass::TypeAlias
    ) {
        return &[];
    }
    let Some(node) = ModelLexicalService.node_at(read.tree, owner) else {
        return &[];
    };
    let declared = if let AnyNodeRef::StmtFunctionDef(function) = node {
        function.type_params.as_deref()
    } else if let AnyNodeRef::StmtClassDef(class) = node {
        class.type_params.as_deref()
    } else if let AnyNodeRef::StmtTypeAlias(alias) = node {
        alias.type_params.as_deref()
    } else {
        None
    };
    declared.map_or(&[], |parameters| &parameters.type_params)
}

/// Tells `step` the scope of each of the type parameters `parameters` named as the read, at `depth` (PEP 695).
fn named_in<F>(
    read: ModelRead<'_>,
    parameters: &[TypeParam],
    each: &FlowRead,
    depth: Integer,
    step: &mut F,
) where
    F: FnMut(Position, Integer),
{
    for parameter in parameters {
        let id = ModelLexicalService.id_of(parameter);
        if ModelDefinitionsService
            .definition_of(&read.model.definitions, id)
            .is_some_and(|found| found.name == each.name)
        {
            step(id, depth);
        }
    }
}

/// Tells `step` the type parameters the read sees from a header: of each definition between the read and the scope it is
/// evaluated in whose bases, annotations, return, type parameters or alias value hold the read, not its decorators and not its
/// own parameters' defaults. Answers the depth of the read's own scope: 1 after such a definition's type parameters, which are
/// a namespace before it whether or not one of them has the name, and 0 with none.
fn headed<F>(read: ModelRead<'_>, each: &FlowRead, step: &mut F) -> Integer
where
    F: FnMut(Position, Integer),
{
    let (lexical, tree) = (&read.model.lexical, read.tree);
    let mut own = Integer::from(0);
    // The callable whose parameter's default holds the read: a default's parameter, its parameters, then the callable.
    let mut defaulted = None;
    let mut child = each.at;
    let mut above = ModelLexicalService.parent_of(tree, child);
    while above != each.scope && above != child {
        if ModelLexicalService.entry(&lexical.class, above) == NodeClass::ParameterWithDefault
            && ModelLexicalService.entry(&lexical.class, child) != NodeClass::Parameter
        {
            defaulted = Some(
                ModelLexicalService.parent_of(tree, ModelLexicalService.parent_of(tree, above)),
            );
        }
        let parameters = type_parameters(read, above);
        if !parameters.is_empty()
            && defaulted != Some(above)
            && !matches!(
                ModelLexicalService.node_at(tree, child),
                Some(AnyNodeRef::Decorator(_))
            )
        {
            own = Integer::from(1);
            named_in(read, parameters, each, Integer::from(0), step);
        }
        child = above;
        above = ModelLexicalService.parent_of(tree, above);
    }
    own
}

/// The `lookup_path` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LookupPathService;

impl LookupPath for LookupPathService {
    fn stepped<F>(&self, read: ModelRead<'_>, each: &FlowRead, step: &mut F)
    where
        F: FnMut(Position, Integer),
    {
        let lexical = &read.model.lexical;
        let mut depth = headed(read, each, step);
        let mut scope = each.scope;
        loop {
            // 4.2.2: a class block's names are not visible from the blocks nested in it.
            let skipped = scope != each.scope
                && ModelLexicalService.entry(&lexical.class, scope) == NodeClass::ClassDef;
            if !skipped {
                step(scope, depth);
                depth = Integer::from(i64::from(depth).saturating_add(1));
                // 7.12: after a block that declares the name global, the name is the module's.
                if scope != MODULE
                    && ModelDeclarationsService.redirect_of(lexical, scope, each.name)
                        == Some(ScopeRedirect::Global)
                {
                    step(MODULE, depth);
                    return;
                }
            }
            // 4.2.2, 7.5: a deletion binds; a name a block deletes and declares neither global nor nonlocal is the block's own.
            if each.context == FlowContext::Deletion
                && ModelDeclarationsService
                    .redirect_of(lexical, scope, each.name)
                    .is_none()
            {
                return;
            }
            if scope == MODULE {
                return;
            }
            let parameters = type_parameters(read, scope);
            if !parameters.is_empty() {
                named_in(read, parameters, each, depth, step);
                depth = Integer::from(i64::from(depth).saturating_add(1));
            }
            scope = ModelLexicalService.scope_at(lexical, scope);
        }
    }
}
