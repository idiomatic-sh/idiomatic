//! The `node_fields` service: the field each child of a node fills, read from the typed node (the fields of `Python.asdl`, by
//! structure), in the order the children stand in the file. The engine's node table holds a field per child; the parser's walk
//! gives each child without one, so the walk asks here as it opens a node and hands each child its field as the child opens.

use super::interface::NodeFields;
use crate::domain::expression_fields::interface::{ExpressionFields as _, ProjectExpressions as _};
use crate::domain::expression_fields::service::ExpressionFieldsService;

use crate::domain::labels::types::Field;
use crate::domain::node::types::{ChildField, Placed};
use ruff_python_ast::{AnyNodeRef, Stmt};

/// Adds every statement of a block under one field.
fn block<'t>(out: &mut Vec<ChildField<'t>>, field: Field, statements: &'t [Stmt]) {
    for statement in statements {
        ExpressionFieldsService.put(out, field, statement);
    }
}

/// The fields of a module expression, a function, a class and their parts.
fn definition_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::ModExpression(module) = node {
        ExpressionFieldsService.put(out, Field::Body, module.body.as_ref());
    } else if let AnyNodeRef::StmtFunctionDef(function) = node {
        for decorator in &function.decorator_list {
            ExpressionFieldsService.put(out, Field::DecoratorList, decorator);
        }
        ExpressionFieldsService.put(out, Field::Name, &function.name);
        if let Some(parameters) = &function.type_params {
            ExpressionFieldsService.put(out, Field::TypeParams, parameters.as_ref());
        }
        ExpressionFieldsService.put(out, Field::Args, function.parameters.as_ref());
        ExpressionFieldsService.maybe(out, Field::Returns, function.returns.as_deref());
        block(out, Field::Body, &function.body);
    } else if let AnyNodeRef::StmtClassDef(class) = node {
        for decorator in &class.decorator_list {
            ExpressionFieldsService.put(out, Field::DecoratorList, decorator);
        }
        ExpressionFieldsService.put(out, Field::Name, &class.name);
        if let Some(parameters) = &class.type_params {
            ExpressionFieldsService.put(out, Field::TypeParams, parameters.as_ref());
        }
        block(out, Field::Body, &class.body);
    } else if let AnyNodeRef::ExprLambda(lambda) = node {
        if let Some(parameters) = &lambda.parameters {
            ExpressionFieldsService.put(out, Field::Args, parameters.as_ref());
        }
        ExpressionFieldsService.put(out, Field::Body, lambda.body.as_ref());
    } else if let AnyNodeRef::Parameters(parameters) = node {
        for parameter in &parameters.posonlyargs {
            ExpressionFieldsService.put(out, Field::Posonlyargs, parameter);
        }
        for parameter in &parameters.args {
            ExpressionFieldsService.put(out, Field::Args, parameter);
        }
        if let Some(parameter) = &parameters.vararg {
            ExpressionFieldsService.put(out, Field::Vararg, parameter.as_ref());
        }
        for parameter in &parameters.kwonlyargs {
            ExpressionFieldsService.put(out, Field::Kwonlyargs, parameter);
        }
        if let Some(parameter) = &parameters.kwarg {
            ExpressionFieldsService.put(out, Field::Kwarg, parameter.as_ref());
        }
    } else if let AnyNodeRef::Parameter(parameter) = node {
        ExpressionFieldsService.put(out, Field::Arg, &parameter.name);
        ExpressionFieldsService.maybe(out, Field::Annotation, parameter.annotation.as_deref());
    } else if let AnyNodeRef::Decorator(decorator) = node {
        ExpressionFieldsService.put(out, Field::None, &decorator.expression);
    } else if let AnyNodeRef::StmtTypeAlias(alias) = node {
        ExpressionFieldsService.put(out, Field::Name, alias.name.as_ref());
        if let Some(parameters) = &alias.type_params {
            ExpressionFieldsService.put(out, Field::TypeParams, parameters.as_ref());
        }
        ExpressionFieldsService.put(out, Field::Value, alias.value.as_ref());
    } else if let AnyNodeRef::TypeParamTypeVar(parameter) = node {
        ExpressionFieldsService.put(out, Field::Name, &parameter.name);
        ExpressionFieldsService.maybe(out, Field::Bound, parameter.bound.as_deref());
        ExpressionFieldsService.maybe(out, Field::DefaultValue, parameter.default.as_deref());
    } else if let AnyNodeRef::TypeParamTypeVarTuple(parameter) = node {
        ExpressionFieldsService.put(out, Field::Name, &parameter.name);
        ExpressionFieldsService.maybe(out, Field::DefaultValue, parameter.default.as_deref());
    } else if let AnyNodeRef::TypeParamParamSpec(parameter) = node {
        ExpressionFieldsService.put(out, Field::Name, &parameter.name);
        ExpressionFieldsService.maybe(out, Field::DefaultValue, parameter.default.as_deref());
    } else {
        // Other node kinds are handled by sibling helpers.
    }
}

/// The fields of assignment, loop, conditional, and context-manager statements.
fn control_and_binding_statement_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::StmtReturn(statement) = node {
        ExpressionFieldsService.maybe(out, Field::Value, statement.value.as_deref());
    } else if let AnyNodeRef::StmtDelete(statement) = node {
        ExpressionFieldsService.each(out, Field::Targets, &statement.targets);
    } else if let AnyNodeRef::StmtAssign(statement) = node {
        ExpressionFieldsService.each(out, Field::Targets, &statement.targets);
        ExpressionFieldsService.put(out, Field::Value, statement.value.as_ref());
    } else if let AnyNodeRef::StmtAugAssign(statement) = node {
        ExpressionFieldsService.put(out, Field::Target, statement.target.as_ref());
        ExpressionFieldsService.put(out, Field::Value, statement.value.as_ref());
    } else if let AnyNodeRef::StmtAnnAssign(statement) = node {
        ExpressionFieldsService.put(out, Field::Target, statement.target.as_ref());
        ExpressionFieldsService.put(out, Field::Annotation, statement.annotation.as_ref());
        ExpressionFieldsService.maybe(out, Field::Value, statement.value.as_deref());
    } else if let AnyNodeRef::StmtFor(statement) = node {
        ExpressionFieldsService.put(out, Field::Target, statement.target.as_ref());
        ExpressionFieldsService.put(out, Field::Iter, statement.iter.as_ref());
        block(out, Field::Body, &statement.body);
        block(out, Field::Orelse, &statement.orelse);
    } else if let AnyNodeRef::StmtWhile(statement) = node {
        ExpressionFieldsService.put(out, Field::Test, statement.test.as_ref());
        block(out, Field::Body, &statement.body);
        block(out, Field::Orelse, &statement.orelse);
    } else if let AnyNodeRef::StmtIf(statement) = node {
        ExpressionFieldsService.put(out, Field::Test, statement.test.as_ref());
        block(out, Field::Body, &statement.body);
        for clause in &statement.elif_else_clauses {
            ExpressionFieldsService.put(out, Field::Orelse, clause);
        }
    } else if let AnyNodeRef::ElifElseClause(clause) = node {
        ExpressionFieldsService.maybe(out, Field::Test, clause.test.as_ref());
        block(out, Field::Body, &clause.body);
    } else if let AnyNodeRef::StmtWith(statement) = node {
        for item in &statement.items {
            ExpressionFieldsService.put(out, Field::Items, item);
        }
        block(out, Field::Body, &statement.body);
    } else if let AnyNodeRef::WithItem(item) = node {
        ExpressionFieldsService.put(out, Field::ContextExpr, &item.context_expr);
        ExpressionFieldsService.maybe(out, Field::OptionalVars, item.optional_vars.as_deref());
    } else {
        // Remaining statements are handled by `exception_import_and_match_fields`.
    }
}

/// The fields of exception, assertion, import, scope-directive, expression, and match statements.
fn exception_import_and_match_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::StmtRaise(statement) = node {
        ExpressionFieldsService.maybe(out, Field::Exc, statement.exc.as_deref());
        ExpressionFieldsService.maybe(out, Field::Cause, statement.cause.as_deref());
    } else if let AnyNodeRef::StmtTry(statement) = node {
        block(out, Field::Body, &statement.body);
        for handler in &statement.handlers {
            ExpressionFieldsService.put(out, Field::Handlers, handler);
        }
        block(out, Field::Orelse, &statement.orelse);
        block(out, Field::Finalbody, &statement.finalbody);
    } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = node {
        ExpressionFieldsService.maybe(out, Field::Type, handler.type_.as_deref());
        if let Some(name) = &handler.name {
            ExpressionFieldsService.put(out, Field::Name, name);
        }
        block(out, Field::Body, &handler.body);
    } else if let AnyNodeRef::StmtAssert(statement) = node {
        ExpressionFieldsService.put(out, Field::Test, statement.test.as_ref());
        ExpressionFieldsService.maybe(out, Field::Msg, statement.msg.as_deref());
    } else if let AnyNodeRef::StmtImport(statement) = node {
        for alias in &statement.names {
            ExpressionFieldsService.put(out, Field::Names, alias);
        }
    } else if let AnyNodeRef::StmtImportFrom(statement) = node {
        if let Some(module) = &statement.module {
            ExpressionFieldsService.put(out, Field::Module, module);
        }
        for alias in &statement.names {
            ExpressionFieldsService.put(out, Field::Names, alias);
        }
    } else if let AnyNodeRef::Alias(alias) = node {
        ExpressionFieldsService.put(out, Field::Name, &alias.name);
        if let Some(name) = &alias.asname {
            ExpressionFieldsService.put(out, Field::Asname, name);
        }
    } else if let AnyNodeRef::StmtGlobal(statement) = node {
        for name in &statement.names {
            ExpressionFieldsService.put(out, Field::Names, name);
        }
    } else if let AnyNodeRef::StmtNonlocal(statement) = node {
        for name in &statement.names {
            ExpressionFieldsService.put(out, Field::Names, name);
        }
    } else if let AnyNodeRef::StmtExpr(statement) = node {
        ExpressionFieldsService.put(out, Field::Value, statement.value.as_ref());
    } else if let AnyNodeRef::StmtMatch(statement) = node {
        ExpressionFieldsService.put(out, Field::Subject, statement.subject.as_ref());
        for case in &statement.cases {
            ExpressionFieldsService.put(out, Field::Cases, case);
        }
    } else if let AnyNodeRef::MatchCase(case) = node {
        ExpressionFieldsService.put(out, Field::Pattern, &case.pattern);
        ExpressionFieldsService.maybe(out, Field::Guard, case.guard.as_deref());
        block(out, Field::Body, &case.body);
    } else {
        // Other node kinds are handled by sibling helpers.
    }
}

/// The fields of a statement that is no definition.
fn statement_fields<'t>(node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>) {
    control_and_binding_statement_fields(node, out);
    exception_import_and_match_fields(node, out);
}

/// The fields of the two nodes whose children's fields depend on where the node stands: a call's arguments are a class's bases
/// under a class, and a parameter with a default stands for its parameter, in the list that holds it.
fn clause_fields<'t>(placed: Placed<'t>, out: &mut Vec<ChildField<'t>>) {
    if let AnyNodeRef::Arguments(arguments) = placed.node {
        let positional = if matches!(placed.parent, Some(AnyNodeRef::StmtClassDef(_))) {
            Field::Bases
        } else {
            Field::Args
        };
        for argument in arguments.iter_source_order() {
            match argument {
                ruff_python_ast::ArgOrKeyword::Arg(expression) => {
                    ExpressionFieldsService.put(out, positional, expression);
                }
                ruff_python_ast::ArgOrKeyword::Keyword(keyword) => {
                    ExpressionFieldsService.put(out, Field::Keywords, keyword);
                }
            }
        }
    } else if let AnyNodeRef::ParameterWithDefault(parameter) = placed.node {
        ExpressionFieldsService.put(out, placed.field, &parameter.parameter);
        let defaults = if placed.field == Field::Kwonlyargs {
            Field::KwDefaults
        } else {
            Field::Defaults
        };
        ExpressionFieldsService.maybe(out, defaults, parameter.default.as_deref());
    } else {
        // Other node kinds are handled by sibling helpers.
    }
}

/// The `node_fields` concept's implementation.
#[derive(Debug)]
pub(crate) struct NodeFieldsService<'i, I> {
    /// Kit borrowed from the module or embedded walker.
    instruments: &'i I,
}

impl<'i, I: ryo_language::Instruments> NodeFieldsService<'i, I> {
    /// Bind field placement to the parser worker without cloning its kit.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> NodeFields for NodeFieldsService<'_, I> {
    fn module_body<'t>(
        &self,
        module: &'t ruff_python_ast::ModModule,
        out: &mut Vec<ChildField<'t>>,
    ) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(NodeFieldsService.module_body)
            )
            .into(),
            || block(out, Field::Body, &module.body),
        );
    }

    fn child_fields<'t>(&self, placed: Placed<'t>, out: &mut Vec<ChildField<'t>>) {
        if let AnyNodeRef::ModModule(module) = placed.node {
            self.module_body(module, out);
            return;
        }
        definition_fields(placed.node, out);
        statement_fields(placed.node, out);
        clause_fields(placed, out);
        ExpressionFieldsService
            .writer(self.instruments)
            .expression_child_fields(placed.node, out);
    }
}
