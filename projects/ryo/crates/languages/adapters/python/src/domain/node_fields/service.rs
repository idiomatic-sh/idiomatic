//! The `node_fields` service: the field each child of a node fills, read from the typed node (the fields of `Python.asdl`, by
//! structure), in the order the children stand in the file. The engine's node table holds a field per child; the parser's walk
//! gives each child without one, so the walk asks here as it opens a node and hands each child its field as the child opens.
use super::interface::NodeFieldsServicePort;
use crate::domain::expression_fields::interface::ExpressionFieldsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::node::types::{ChildFields, OptionalExpr, Placed};
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, ModModule, Stmt};
use ryo_language::Instruments;

/// Place statement and expression fields with one root-selected expression writer.
#[derive(Clone, Debug)]
pub(super) struct NodeFieldsService<I, E> {
    /// Kit selected by the Python root.
    instruments: I,
    /// Projects expression children for the module and embedded annotations.
    expressions: E,
}

impl<I: Instruments, E: ExpressionFieldsServicePort> NodeFieldsService<I, E> {
    /// Bind field projections once per parser.
    pub(super) const fn new(instruments: I, expressions: E) -> Self {
        Self {
            instruments,
            expressions,
        }
    }

    /// Adds every statement of a block under one field.
    fn block<'t>(&self, out: &mut ChildFields<'t>, field: Field, statements: &'t [Stmt]) {
        for statement in statements {
            self.expressions.put(out, field, statement);
        }
    }

    /// The fields of a module expression, a function, a class and their parts.
    fn definition_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::ModExpression(module) = node {
            self.expressions.put(out, Field::Body, module.body.as_ref());
        } else if let AnyNodeRef::StmtFunctionDef(function) = node {
            for decorator in &function.decorator_list {
                self.expressions.put(out, Field::DecoratorList, decorator);
            }
            self.expressions.put(out, Field::Name, &function.name);
            if let Some(parameters) = &function.type_params {
                self.expressions
                    .put(out, Field::TypeParams, parameters.as_ref());
            }
            self.expressions
                .put(out, Field::Args, function.parameters.as_ref());
            self.expressions.maybe(
                out,
                Field::Returns,
                OptionalExpr::from(function.returns.as_deref()),
            );
            self.block(out, Field::Body, &function.body);
        } else if let AnyNodeRef::StmtClassDef(class) = node {
            for decorator in &class.decorator_list {
                self.expressions.put(out, Field::DecoratorList, decorator);
            }
            self.expressions.put(out, Field::Name, &class.name);
            if let Some(parameters) = &class.type_params {
                self.expressions
                    .put(out, Field::TypeParams, parameters.as_ref());
            }
            self.block(out, Field::Body, &class.body);
        } else if let AnyNodeRef::ExprLambda(lambda) = node {
            if let Some(parameters) = &lambda.parameters {
                self.expressions.put(out, Field::Args, parameters.as_ref());
            }
            self.expressions.put(out, Field::Body, lambda.body.as_ref());
        } else if let AnyNodeRef::Parameters(parameters) = node {
            for parameter in &parameters.posonlyargs {
                self.expressions.put(out, Field::Posonlyargs, parameter);
            }
            for parameter in &parameters.args {
                self.expressions.put(out, Field::Args, parameter);
            }
            if let Some(parameter) = &parameters.vararg {
                self.expressions.put(out, Field::Vararg, parameter.as_ref());
            }
            for parameter in &parameters.kwonlyargs {
                self.expressions.put(out, Field::Kwonlyargs, parameter);
            }
            if let Some(parameter) = &parameters.kwarg {
                self.expressions.put(out, Field::Kwarg, parameter.as_ref());
            }
        } else if let AnyNodeRef::Parameter(parameter) = node {
            self.expressions.put(out, Field::Arg, &parameter.name);
            self.expressions.maybe(
                out,
                Field::Annotation,
                OptionalExpr::from(parameter.annotation.as_deref()),
            );
        } else if let AnyNodeRef::Decorator(decorator) = node {
            self.expressions
                .put(out, Field::None, &decorator.expression);
        } else if let AnyNodeRef::StmtTypeAlias(alias) = node {
            self.expressions.put(out, Field::Name, alias.name.as_ref());
            if let Some(parameters) = &alias.type_params {
                self.expressions
                    .put(out, Field::TypeParams, parameters.as_ref());
            }
            self.expressions
                .put(out, Field::Value, alias.value.as_ref());
        } else if let AnyNodeRef::TypeParamTypeVar(parameter) = node {
            self.expressions.put(out, Field::Name, &parameter.name);
            self.expressions.maybe(
                out,
                Field::Bound,
                OptionalExpr::from(parameter.bound.as_deref()),
            );
            self.expressions.maybe(
                out,
                Field::DefaultValue,
                OptionalExpr::from(parameter.default.as_deref()),
            );
        } else if let AnyNodeRef::TypeParamTypeVarTuple(parameter) = node {
            self.expressions.put(out, Field::Name, &parameter.name);
            self.expressions.maybe(
                out,
                Field::DefaultValue,
                OptionalExpr::from(parameter.default.as_deref()),
            );
        } else if let AnyNodeRef::TypeParamParamSpec(parameter) = node {
            self.expressions.put(out, Field::Name, &parameter.name);
            self.expressions.maybe(
                out,
                Field::DefaultValue,
                OptionalExpr::from(parameter.default.as_deref()),
            );
        } else {
            // Other node kinds are handled by sibling helpers.
        }
    }

    /// The fields of assignment, loop, conditional, and context-manager statements.
    fn control_and_binding_statement_fields<'t>(
        &self,
        node: AnyNodeRef<'t>,
        out: &mut ChildFields<'t>,
    ) {
        if let AnyNodeRef::StmtReturn(statement) = node {
            self.expressions.maybe(
                out,
                Field::Value,
                OptionalExpr::from(statement.value.as_deref()),
            );
        } else if let AnyNodeRef::StmtDelete(statement) = node {
            self.expressions
                .each(out, Field::Targets, &statement.targets);
        } else if let AnyNodeRef::StmtAssign(statement) = node {
            self.expressions
                .each(out, Field::Targets, &statement.targets);
            self.expressions
                .put(out, Field::Value, statement.value.as_ref());
        } else if let AnyNodeRef::StmtAugAssign(statement) = node {
            self.expressions
                .put(out, Field::Target, statement.target.as_ref());
            self.expressions
                .put(out, Field::Value, statement.value.as_ref());
        } else if let AnyNodeRef::StmtAnnAssign(statement) = node {
            self.expressions
                .put(out, Field::Target, statement.target.as_ref());
            self.expressions
                .put(out, Field::Annotation, statement.annotation.as_ref());
            self.expressions.maybe(
                out,
                Field::Value,
                OptionalExpr::from(statement.value.as_deref()),
            );
        } else if let AnyNodeRef::StmtFor(statement) = node {
            self.expressions
                .put(out, Field::Target, statement.target.as_ref());
            self.expressions
                .put(out, Field::Iter, statement.iter.as_ref());
            self.block(out, Field::Body, &statement.body);
            self.block(out, Field::Orelse, &statement.orelse);
        } else if let AnyNodeRef::StmtWhile(statement) = node {
            self.expressions
                .put(out, Field::Test, statement.test.as_ref());
            self.block(out, Field::Body, &statement.body);
            self.block(out, Field::Orelse, &statement.orelse);
        } else if let AnyNodeRef::StmtIf(statement) = node {
            self.expressions
                .put(out, Field::Test, statement.test.as_ref());
            self.block(out, Field::Body, &statement.body);
            for clause in &statement.elif_else_clauses {
                self.expressions.put(out, Field::Orelse, clause);
            }
        } else if let AnyNodeRef::ElifElseClause(clause) = node {
            self.expressions
                .maybe(out, Field::Test, OptionalExpr::from(clause.test.as_ref()));
            self.block(out, Field::Body, &clause.body);
        } else if let AnyNodeRef::StmtWith(statement) = node {
            for item in &statement.items {
                self.expressions.put(out, Field::Items, item);
            }
            self.block(out, Field::Body, &statement.body);
        } else if let AnyNodeRef::WithItem(item) = node {
            self.expressions
                .put(out, Field::ContextExpr, &item.context_expr);
            self.expressions.maybe(
                out,
                Field::OptionalVars,
                OptionalExpr::from(item.optional_vars.as_deref()),
            );
        } else {
            // Remaining statements are handled by `exception_import_and_match_fields`.
        }
    }

    /// The fields of exception, assertion, import, scope-directive, expression, and match statements.
    fn exception_import_and_match_fields<'t>(
        &self,
        node: AnyNodeRef<'t>,
        out: &mut ChildFields<'t>,
    ) {
        if let AnyNodeRef::StmtRaise(statement) = node {
            self.expressions.maybe(
                out,
                Field::Exc,
                OptionalExpr::from(statement.exc.as_deref()),
            );
            self.expressions.maybe(
                out,
                Field::Cause,
                OptionalExpr::from(statement.cause.as_deref()),
            );
        } else if let AnyNodeRef::StmtTry(statement) = node {
            self.block(out, Field::Body, &statement.body);
            for handler in &statement.handlers {
                self.expressions.put(out, Field::Handlers, handler);
            }
            self.block(out, Field::Orelse, &statement.orelse);
            self.block(out, Field::Finalbody, &statement.finalbody);
        } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = node {
            self.expressions.maybe(
                out,
                Field::Type,
                OptionalExpr::from(handler.type_.as_deref()),
            );
            if let Some(name) = &handler.name {
                self.expressions.put(out, Field::Name, name);
            }
            self.block(out, Field::Body, &handler.body);
        } else if let AnyNodeRef::StmtAssert(statement) = node {
            self.expressions
                .put(out, Field::Test, statement.test.as_ref());
            self.expressions.maybe(
                out,
                Field::Msg,
                OptionalExpr::from(statement.msg.as_deref()),
            );
        } else if let AnyNodeRef::StmtImport(statement) = node {
            for alias in &statement.names {
                self.expressions.put(out, Field::Names, alias);
            }
        } else if let AnyNodeRef::StmtImportFrom(statement) = node {
            if let Some(module) = &statement.module {
                self.expressions.put(out, Field::Module, module);
            }
            for alias in &statement.names {
                self.expressions.put(out, Field::Names, alias);
            }
        } else if let AnyNodeRef::Alias(alias) = node {
            self.expressions.put(out, Field::Name, &alias.name);
            if let Some(name) = &alias.asname {
                self.expressions.put(out, Field::Asname, name);
            }
        } else if let AnyNodeRef::StmtGlobal(statement) = node {
            for name in &statement.names {
                self.expressions.put(out, Field::Names, name);
            }
        } else if let AnyNodeRef::StmtNonlocal(statement) = node {
            for name in &statement.names {
                self.expressions.put(out, Field::Names, name);
            }
        } else if let AnyNodeRef::StmtExpr(statement) = node {
            self.expressions
                .put(out, Field::Value, statement.value.as_ref());
        } else if let AnyNodeRef::StmtMatch(statement) = node {
            self.expressions
                .put(out, Field::Subject, statement.subject.as_ref());
            for case in &statement.cases {
                self.expressions.put(out, Field::Cases, case);
            }
        } else if let AnyNodeRef::MatchCase(case) = node {
            self.expressions.put(out, Field::Pattern, &case.pattern);
            self.expressions
                .maybe(out, Field::Guard, OptionalExpr::from(case.guard.as_deref()));
            self.block(out, Field::Body, &case.body);
        } else {
            // Other node kinds are handled by sibling helpers.
        }
    }

    /// The fields of a statement that is no definition.
    fn statement_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut ChildFields<'t>) {
        self.control_and_binding_statement_fields(node, out);
        self.exception_import_and_match_fields(node, out);
    }

    /// The fields of the two nodes whose children's fields depend on where the node stands: a call's arguments are a class's bases
    /// under a class, and a parameter with a default stands for its parameter, in the list that holds it.
    fn clause_fields<'t>(&self, placed: Placed<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::Arguments(arguments) = placed.node {
            let positional = if matches!(placed.parent, Some(AnyNodeRef::StmtClassDef(_))) {
                Field::Bases
            } else {
                Field::Args
            };
            for argument in arguments.iter_source_order() {
                match argument {
                    ArgOrKeyword::Arg(expression) => {
                        self.expressions.put(out, positional, expression);
                    }
                    ArgOrKeyword::Keyword(keyword) => {
                        self.expressions.put(out, Field::Keywords, keyword);
                    }
                }
            }
        } else if let AnyNodeRef::ParameterWithDefault(parameter) = placed.node {
            self.expressions
                .put(out, placed.field, &parameter.parameter);
            let defaults = if placed.field == Field::Kwonlyargs {
                Field::KwDefaults
            } else {
                Field::Defaults
            };
            self.expressions.maybe(
                out,
                defaults,
                OptionalExpr::from(parameter.default.as_deref()),
            );
        } else {
            // Other node kinds are handled by sibling helpers.
        }
    }
}

impl<I: Instruments, E: ExpressionFieldsServicePort> NodeFieldsServicePort
    for NodeFieldsService<I, E>
{
    fn module_body<'t>(&self, module: &'t ModModule, out: &mut ChildFields<'t>) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(NodeFieldsService.module_body)
            )
            .into(),
            || self.block(out, Field::Body, &module.body),
        );
    }

    fn child_fields<'t>(&self, placed: Placed<'t>, out: &mut ChildFields<'t>) {
        if let AnyNodeRef::ModModule(module) = placed.node {
            self.module_body(module, out);
            return;
        }
        self.definition_fields(placed.node, out);
        self.statement_fields(placed.node, out);
        self.clause_fields(placed, out);
        self.expressions.expression_child_fields(placed.node, out);
    }
}
