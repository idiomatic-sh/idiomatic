//! Direct child enumeration for `ruff_tree` statements, declarations, and parameters.

use super::super::schemas;
use super::super::types::{AnnotationOrigin, KnownEmit, ParentNode, PyNode, StringContext};
use super::children_expr::{self, AllSink, ChildEmit, FilteredSink};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, NodeKind as RuffNode, Stmt};
use ryo_language::{FieldCode, Flag, KindBits};

/// Append direct child productions of `parent` in exact source order with ASDL field roles.
pub(in super::super) fn push_children<'ast>(parent: PyNode<'ast>, out: &mut Vec<PyNode<'ast>>) {
    let mut sink = AllSink(out);
    emit_children(parent, &mut sink);
}

/// Append direct child productions of `parent` matching `wanted` in exact source order.
pub(in super::super) fn push_field_children<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut sink = FilteredSink { wanted, out };
    emit_children(parent, &mut sink);
}

/// Stateful wrapper emitting direct child productions into a `ChildEmit` sink.
struct ChildEmitter<'a, S> {
    /// Destination child sink.
    sink: &'a mut S,
}

impl<'ast, S> ChildEmitter<'_, S>
where
    S: ChildEmit<'ast>,
{
    /// Emit a slice of statement nodes under `field` in exact source order.
    #[inline]
    fn emit_stmts(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
        stmts: &'ast [Stmt],
        field: Field,
    ) {
        for stmt in stmts {
            match schemas::stmt_kind_info(stmt) {
                schemas::StmtKindInfo::NoTag(kind, leaf) => {
                    self.sink.emit_known(KnownEmit {
                        parent_ast,
                        child_strings: strings,
                        origin,
                        ast: AnyNodeRef::from(stmt),
                        field,
                        kind,
                        leaf,
                    });
                }
                schemas::StmtKindInfo::WithTag => {
                    self.sink
                        .emit(parent_ast, strings, origin, AnyNodeRef::from(stmt), field);
                }
            }
        }
    }

    /// Emit one compile-time-known branch child (`OperatorTag::Absent`).
    #[inline]
    fn emit_branch(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
        kind: KindBits,
    ) {
        self.sink.emit_known(KnownEmit {
            parent_ast,
            child_strings: strings,
            origin,
            ast,
            field,
            kind,
            leaf: Flag::Lowered,
        });
    }

    /// Emit direct children for module, function, and class declarations.
    #[inline]
    fn emit_decl_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::ModModule(module) = parent_ast {
            self.emit_stmts(parent_ast, strings, origin, &module.body, Field::Body);
        } else if let AnyNodeRef::ModExpression(module) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                module.body.as_ref(),
                Field::Body,
            );
        } else if let AnyNodeRef::StmtFunctionDef(func) = parent_ast {
            for dec in &func.decorator_list {
                self.emit_branch(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::Decorator(dec),
                    Field::DecoratorList,
                    const { syntax_types::kind_bits(Kind::Extra(Extra::Decorator)) },
                );
            }
            self.sink
                .emit_ident(parent_ast, strings, origin, &func.name, Field::Name);
            if let Some(tp) = &func.type_params {
                self.emit_branch(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::TypeParams(tp.as_ref()),
                    Field::TypeParams,
                    const { syntax_types::kind_bits(Kind::Extra(Extra::TypeParams)) },
                );
            }
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameters(func.parameters.as_ref()),
                Field::Args,
                const { syntax_types::kind_bits(Kind::Node(Node::Arguments)) },
            );
            if let Some(ret) = &func.returns {
                self.sink
                    .emit_expr(parent_ast, strings, origin, ret.as_ref(), Field::Returns);
            }
            self.emit_stmts(parent_ast, strings, origin, &func.body, Field::Body);
        } else if let AnyNodeRef::StmtClassDef(cls) = parent_ast {
            for dec in &cls.decorator_list {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::Decorator(dec),
                    Field::DecoratorList,
                );
            }
            self.sink
                .emit_ident(parent_ast, strings, origin, &cls.name, Field::Name);
            if let Some(tp) = &cls.type_params {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::TypeParams(tp.as_ref()),
                    Field::TypeParams,
                );
            }
            if let Some(args) = &cls.arguments {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::Arguments(args.as_ref()),
                    Field::None,
                );
            }
            self.emit_stmts(parent_ast, strings, origin, &cls.body, Field::Body);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for return, delete, type-alias, and assignment statements.
    fn emit_assign_stmt_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::StmtReturn(stmt) = parent_ast {
            if let Some(val) = &stmt.value {
                self.sink
                    .emit_expr(parent_ast, strings, origin, val.as_ref(), Field::Value);
            }
        } else if let AnyNodeRef::StmtDelete(stmt) = parent_ast {
            for target in &stmt.targets {
                self.sink
                    .emit_expr(parent_ast, strings, origin, target, Field::Targets);
            }
        } else if let AnyNodeRef::StmtTypeAlias(stmt) = parent_ast {
            self.sink
                .emit_expr(parent_ast, strings, origin, stmt.name.as_ref(), Field::Name);
            if let Some(tp) = &stmt.type_params {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::TypeParams(tp.as_ref()),
                    Field::TypeParams,
                );
            }
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.value.as_ref(),
                Field::Value,
            );
        } else if let AnyNodeRef::StmtAssign(stmt) = parent_ast {
            for target in &stmt.targets {
                self.sink
                    .emit_expr(parent_ast, strings, origin, target, Field::Targets);
            }
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.value.as_ref(),
                Field::Value,
            );
        } else if let AnyNodeRef::StmtAugAssign(stmt) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.target.as_ref(),
                Field::Target,
            );
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.value.as_ref(),
                Field::Value,
            );
        } else if let AnyNodeRef::StmtAnnAssign(stmt) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.target.as_ref(),
                Field::Target,
            );
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.annotation.as_ref(),
                Field::Annotation,
            );
            if let Some(val) = &stmt.value {
                self.sink
                    .emit_expr(parent_ast, strings, origin, val.as_ref(), Field::Value);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for control-flow statements (`for`, `while`, `if`, `elif/else`).
    fn emit_control_stmt_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::StmtFor(stmt) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.target.as_ref(),
                Field::Target,
            );
            self.sink
                .emit_expr(parent_ast, strings, origin, stmt.iter.as_ref(), Field::Iter);
            self.emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body);
            self.emit_stmts(parent_ast, strings, origin, &stmt.orelse, Field::Orelse);
        } else if let AnyNodeRef::StmtWhile(stmt) = parent_ast {
            self.sink
                .emit_expr(parent_ast, strings, origin, stmt.test.as_ref(), Field::Test);
            self.emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body);
            self.emit_stmts(parent_ast, strings, origin, &stmt.orelse, Field::Orelse);
        } else if let AnyNodeRef::StmtIf(stmt) = parent_ast {
            self.sink
                .emit_expr(parent_ast, strings, origin, stmt.test.as_ref(), Field::Test);
            self.emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body);
            for clause in &stmt.elif_else_clauses {
                self.emit_branch(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::ElifElseClause(clause),
                    Field::Orelse,
                    const { syntax_types::kind_bits(Kind::Extra(Extra::ElifElseClause)) },
                );
            }
        } else if let AnyNodeRef::ElifElseClause(clause) = parent_ast {
            if let Some(test) = &clause.test {
                self.sink
                    .emit_expr(parent_ast, strings, origin, test, Field::Test);
            }
            self.emit_stmts(parent_ast, strings, origin, &clause.body, Field::Body);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for `with`, `with_item`, `match`, and `match_case` productions.
    fn emit_with_and_match_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::StmtWith(stmt) = parent_ast {
            for item in &stmt.items {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::WithItem(item),
                    Field::Items,
                );
            }
            self.emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body);
        } else if let AnyNodeRef::WithItem(item) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                &item.context_expr,
                Field::ContextExpr,
            );
            if let Some(vars) = &item.optional_vars {
                self.sink.emit_expr(
                    parent_ast,
                    strings,
                    origin,
                    vars.as_ref(),
                    Field::OptionalVars,
                );
            }
        } else if let AnyNodeRef::StmtMatch(stmt) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.subject.as_ref(),
                Field::Subject,
            );
            for case in &stmt.cases {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::MatchCase(case),
                    Field::Cases,
                );
            }
        } else if let AnyNodeRef::MatchCase(case) = parent_ast {
            self.sink.emit(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::from(&case.pattern),
                Field::Pattern,
            );
            if let Some(guard) = &case.guard {
                self.sink
                    .emit_expr(parent_ast, strings, origin, guard.as_ref(), Field::Guard);
            }
            self.emit_stmts(parent_ast, strings, origin, &case.body, Field::Body);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for exception and assert statements.
    fn emit_misc_stmt_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::StmtRaise(stmt) = parent_ast {
            if let Some(exc) = &stmt.exc {
                self.sink
                    .emit_expr(parent_ast, strings, origin, exc.as_ref(), Field::Exc);
            }
            if let Some(cause) = &stmt.cause {
                self.sink
                    .emit_expr(parent_ast, strings, origin, cause.as_ref(), Field::Cause);
            }
        } else if let AnyNodeRef::StmtTry(stmt) = parent_ast {
            self.emit_stmts(parent_ast, strings, origin, &stmt.body, Field::Body);
            for handler in &stmt.handlers {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::from(handler),
                    Field::Handlers,
                );
            }
            self.emit_stmts(parent_ast, strings, origin, &stmt.orelse, Field::Orelse);
            self.emit_stmts(
                parent_ast,
                strings,
                origin,
                &stmt.finalbody,
                Field::Finalbody,
            );
        } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = parent_ast {
            if let Some(ty) = &handler.type_ {
                self.sink
                    .emit_expr(parent_ast, strings, origin, ty.as_ref(), Field::Type);
            }
            if let Some(name) = &handler.name {
                self.sink
                    .emit_ident(parent_ast, strings, origin, name, Field::Name);
            }
            self.emit_stmts(parent_ast, strings, origin, &handler.body, Field::Body);
        } else if let AnyNodeRef::StmtAssert(stmt) = parent_ast {
            self.sink
                .emit_expr(parent_ast, strings, origin, stmt.test.as_ref(), Field::Test);
            if let Some(msg) = &stmt.msg {
                self.sink
                    .emit_expr(parent_ast, strings, origin, msg.as_ref(), Field::Msg);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for import, alias, global/nonlocal, and expression statements.
    fn emit_import_and_scope_stmt_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::StmtImport(stmt) = parent_ast {
            for alias in &stmt.names {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::Alias(alias),
                    Field::Names,
                );
            }
        } else if let AnyNodeRef::StmtImportFrom(stmt) = parent_ast {
            if let Some(module) = &stmt.module {
                self.sink
                    .emit_ident(parent_ast, strings, origin, module, Field::Module);
            }
            for alias in &stmt.names {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::Alias(alias),
                    Field::Names,
                );
            }
        } else if let AnyNodeRef::Alias(alias) = parent_ast {
            self.sink
                .emit_ident(parent_ast, strings, origin, &alias.name, Field::Name);
            if let Some(asname) = &alias.asname {
                self.sink
                    .emit_ident(parent_ast, strings, origin, asname, Field::Asname);
            }
        } else if let AnyNodeRef::StmtGlobal(stmt) = parent_ast {
            for name in &stmt.names {
                self.sink
                    .emit_ident(parent_ast, strings, origin, name, Field::Names);
            }
        } else if let AnyNodeRef::StmtNonlocal(stmt) = parent_ast {
            for name in &stmt.names {
                self.sink
                    .emit_ident(parent_ast, strings, origin, name, Field::Names);
            }
        } else if let AnyNodeRef::StmtExpr(stmt) = parent_ast {
            self.sink.emit_expr(
                parent_ast,
                strings,
                origin,
                stmt.value.as_ref(),
                Field::Value,
            );
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for decorators and type parameters.
    fn emit_param_and_arg_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        if let AnyNodeRef::Decorator(dec) = parent_ast {
            self.sink
                .emit_expr(parent_ast, strings, origin, &dec.expression, Field::None);
        } else if let AnyNodeRef::TypeParams(tp) = parent_ast {
            for param in &tp.type_params {
                self.sink.emit(
                    parent_ast,
                    strings,
                    origin,
                    AnyNodeRef::from(param),
                    Field::None,
                );
            }
        } else if let AnyNodeRef::TypeParamTypeVar(tp) = parent_ast {
            self.sink
                .emit_ident(parent_ast, strings, origin, &tp.name, Field::Name);
            if let Some(bound) = &tp.bound {
                self.sink
                    .emit_expr(parent_ast, strings, origin, bound.as_ref(), Field::Bound);
            }
            if let Some(default) = &tp.default {
                self.sink.emit_expr(
                    parent_ast,
                    strings,
                    origin,
                    default.as_ref(),
                    Field::DefaultValue,
                );
            }
        } else if let AnyNodeRef::TypeParamTypeVarTuple(tp) = parent_ast {
            self.sink
                .emit_ident(parent_ast, strings, origin, &tp.name, Field::Name);
            if let Some(default) = &tp.default {
                self.sink.emit_expr(
                    parent_ast,
                    strings,
                    origin,
                    default.as_ref(),
                    Field::DefaultValue,
                );
            }
        } else if let AnyNodeRef::TypeParamParamSpec(tp) = parent_ast {
            self.sink
                .emit_ident(parent_ast, strings, origin, &tp.name, Field::Name);
            if let Some(default) = &tp.default {
                self.sink.emit_expr(
                    parent_ast,
                    strings,
                    origin,
                    default.as_ref(),
                    Field::DefaultValue,
                );
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for function parameter lists (`Parameters`).
    fn emit_parameters_children(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        let AnyNodeRef::Parameters(params) = parent_ast else {
            return Flag::Lowered;
        };
        for param in &params.posonlyargs {
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ParameterWithDefault(param),
                Field::Posonlyargs,
                const { syntax_types::kind_bits(Kind::Extra(Extra::ParameterWithDefault)) },
            );
        }
        for param in &params.args {
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ParameterWithDefault(param),
                Field::Args,
                const { syntax_types::kind_bits(Kind::Extra(Extra::ParameterWithDefault)) },
            );
        }
        if let Some(vararg) = &params.vararg {
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameter(vararg.as_ref()),
                Field::Vararg,
                const { syntax_types::kind_bits(Kind::Node(Node::Arg)) },
            );
        }
        for param in &params.kwonlyargs {
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::ParameterWithDefault(param),
                Field::Kwonlyargs,
                const { syntax_types::kind_bits(Kind::Extra(Extra::ParameterWithDefault)) },
            );
        }
        if let Some(kwarg) = &params.kwarg {
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameter(kwarg.as_ref()),
                Field::Kwarg,
                const { syntax_types::kind_bits(Kind::Node(Node::Arg)) },
            );
        }
        Flag::Raised
    }

    /// Emit direct children for individual parameters, call arguments, and keyword arguments.
    fn emit_call_param_children(
        &mut self,
        parent: PyNode<'ast>,
        strings: StringContext,
        origin: AnnotationOrigin,
    ) -> Flag {
        let parent_ast = parent.ast;
        if let AnyNodeRef::ParameterWithDefault(param) = parent_ast {
            self.emit_branch(
                parent_ast,
                strings,
                origin,
                AnyNodeRef::Parameter(&param.parameter),
                parent.field,
                const { syntax_types::kind_bits(Kind::Node(Node::Arg)) },
            );
            let defaults = if parent.field == Field::Kwonlyargs {
                Field::KwDefaults
            } else {
                Field::Defaults
            };
            if let Some(default) = &param.default {
                self.sink
                    .emit_expr(parent_ast, strings, origin, default.as_ref(), defaults);
            }
        } else if let AnyNodeRef::Parameter(param) = parent_ast {
            self.sink
                .emit_ident(parent_ast, strings, origin, &param.name, Field::Arg);
            if let Some(ann) = &param.annotation {
                self.sink
                    .emit_expr(parent_ast, strings, origin, ann.as_ref(), Field::Annotation);
            }
        } else if let AnyNodeRef::Arguments(args) = parent_ast {
            let positional =
                if matches!(parent.parent, ParentNode::Node(AnyNodeRef::StmtClassDef(_))) {
                    Field::Bases
                } else {
                    Field::Args
                };
            for arg in args.iter_source_order() {
                match arg {
                    ArgOrKeyword::Arg(expr) => {
                        self.sink
                            .emit_expr(parent_ast, strings, origin, expr, positional);
                    }
                    ArgOrKeyword::Keyword(kw) => {
                        self.emit_branch(
                            parent_ast,
                            strings,
                            origin,
                            AnyNodeRef::Keyword(kw),
                            Field::Keywords,
                            const { syntax_types::kind_bits(Kind::Node(Node::Keyword)) },
                        );
                    }
                }
            }
        } else if let AnyNodeRef::Keyword(kw) = parent_ast {
            if let Some(arg) = &kw.arg {
                self.sink
                    .emit_ident(parent_ast, strings, origin, arg, Field::Arg);
            }
            self.sink
                .emit_expr(parent_ast, strings, origin, &kw.value, Field::Value);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }
}

/// Emit direct child productions of `parent` into `sink` in exact source order.
#[inline]
pub(super) fn emit_children<'ast, S>(parent: PyNode<'ast>, sink: &mut S)
where
    S: ChildEmit<'ast>,
{
    let parent_ast = parent.ast;
    if schemas::is_leaf(parent_ast) == Flag::Raised {
        return;
    }
    let kind = parent_ast.kind();
    let strings = if kind == RuffNode::ExprFString {
        StringContext::Formatted
    } else if kind == RuffNode::ExprTString {
        StringContext::Template
    } else {
        parent.strings
    };
    let origin = parent.origin;
    let mut emitter = ChildEmitter { sink };
    if emitter.emit_decl_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_assign_stmt_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_control_stmt_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_with_and_match_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_misc_stmt_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_import_and_scope_stmt_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_param_and_arg_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_parameters_children(parent_ast, strings, origin) == Flag::Raised
        || emitter.emit_call_param_children(parent, strings, origin) == Flag::Raised
    {
        return;
    }
    children_expr::emit_expr_and_pattern_children(parent_ast, strings, origin, emitter.sink);
}
