//! Direct child enumeration for `ruff_tree` statements, declarations, and parameters.

use super::super::schemas;
use super::super::types::{KnownEmit, ParentNode, PyNode, StmtKindInfo, StringContext};
use super::children_expr::ChildSink;
use super::children_expr_emit::ChildEmitCtx;
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ruff_python_ast::{
    AnyNodeRef, ArgOrKeyword, FStringPartRef, NodeKind as RuffNode, PatternOrKeyword, Stmt,
};
use ruff_text_size::Ranged as _;
use ryo_language::{FieldCode, Flag, KindBits};

/// Append direct child productions of `parent` in exact source order with ASDL field roles.
pub(in super::super) fn push_children<'ast>(parent: PyNode<'ast>, out: &mut Vec<PyNode<'ast>>) {
    let mut sink = ChildSink::All(out);
    emit_children(parent, &mut sink);
}

/// Append direct child productions of `parent` matching `wanted` in exact source order.
pub(in super::super) fn push_field_children<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    out: &mut Vec<PyNode<'ast>>,
) {
    let mut sink = ChildSink::Filtered { wanted, out };
    emit_children(parent, &mut sink);
}

impl<'ast> ChildEmitCtx<'_, '_, 'ast> {
    /// Emit a slice of statement nodes under `field` in exact source order.
    #[inline]
    fn emit_stmts(&mut self, stmts: &'ast [Stmt], field: Field) {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        for stmt in stmts {
            match schemas::stmt_kind_info(stmt) {
                StmtKindInfo::NoTag(kind, leaf) => {
                    self.sink.emit_known(KnownEmit {
                        parent_ast: p,
                        child_strings: s,
                        origin: o,
                        ast: AnyNodeRef::from(stmt),
                        field,
                        kind,
                        leaf,
                    });
                }
                StmtKindInfo::WithTag => {
                    self.sink.emit(p, s, o, AnyNodeRef::from(stmt), field);
                }
            }
        }
    }

    /// Emit one compile-time-known branch child (`OperatorTag::Absent`).
    #[inline]
    fn emit_branch(&mut self, ast: AnyNodeRef<'ast>, field: Field, kind: KindBits) {
        self.sink.emit_known(KnownEmit {
            parent_ast: self.parent_ast,
            child_strings: self.strings,
            origin: self.origin,
            ast,
            field,
            kind,
            leaf: Flag::Lowered,
        });
    }

    /// Emit direct children for module, function, and class declarations.
    #[inline]
    fn emit_decl_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::ModModule(module) = p {
            self.emit_stmts(&module.body, Field::Body);
        } else if let AnyNodeRef::ModExpression(module) = p {
            self.sink
                .emit_expr(p, s, o, module.body.as_ref(), Field::Body);
        } else if let AnyNodeRef::StmtFunctionDef(func) = p {
            for dec in &func.decorator_list {
                self.emit_branch(
                    AnyNodeRef::Decorator(dec),
                    Field::DecoratorList,
                    const { syntax_types::kind_bits(Kind::Extra(Extra::Decorator)) },
                );
            }
            self.sink.emit_ident(p, s, o, &func.name, Field::Name);
            if let Some(tp) = &func.type_params {
                self.emit_branch(
                    AnyNodeRef::TypeParams(tp.as_ref()),
                    Field::TypeParams,
                    const { syntax_types::kind_bits(Kind::Extra(Extra::TypeParams)) },
                );
            }
            self.emit_branch(
                AnyNodeRef::Parameters(func.parameters.as_ref()),
                Field::Args,
                const { syntax_types::kind_bits(Kind::Node(Node::Arguments)) },
            );
            if let Some(ret) = &func.returns {
                self.sink.emit_expr(p, s, o, ret.as_ref(), Field::Returns);
            }
            self.emit_stmts(&func.body, Field::Body);
        } else if let AnyNodeRef::StmtClassDef(cls) = p {
            for dec in &cls.decorator_list {
                self.sink
                    .emit(p, s, o, AnyNodeRef::Decorator(dec), Field::DecoratorList);
            }
            self.sink.emit_ident(p, s, o, &cls.name, Field::Name);
            if let Some(tp) = &cls.type_params {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::TypeParams(tp.as_ref()),
                    Field::TypeParams,
                );
            }
            if let Some(args) = &cls.arguments {
                self.sink
                    .emit(p, s, o, AnyNodeRef::Arguments(args.as_ref()), Field::None);
            }
            self.emit_stmts(&cls.body, Field::Body);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for return, delete, type-alias, and assignment statements.
    fn emit_assign_stmt_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::StmtReturn(stmt) = p {
            if let Some(val) = &stmt.value {
                self.sink.emit_expr(p, s, o, val.as_ref(), Field::Value);
            }
        } else if let AnyNodeRef::StmtDelete(stmt) = p {
            for target in &stmt.targets {
                self.sink.emit_expr(p, s, o, target, Field::Targets);
            }
        } else if let AnyNodeRef::StmtTypeAlias(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.name.as_ref(), Field::Name);
            if let Some(tp) = &stmt.type_params {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::TypeParams(tp.as_ref()),
                    Field::TypeParams,
                );
            }
            self.sink
                .emit_expr(p, s, o, stmt.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::StmtAssign(stmt) = p {
            for target in &stmt.targets {
                self.sink.emit_expr(p, s, o, target, Field::Targets);
            }
            self.sink
                .emit_expr(p, s, o, stmt.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::StmtAugAssign(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.target.as_ref(), Field::Target);
            self.sink
                .emit_expr(p, s, o, stmt.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::StmtAnnAssign(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.target.as_ref(), Field::Target);
            self.sink
                .emit_expr(p, s, o, stmt.annotation.as_ref(), Field::Annotation);
            if let Some(val) = &stmt.value {
                self.sink.emit_expr(p, s, o, val.as_ref(), Field::Value);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for control-flow statements (`for`, `while`, `if`, `elif/else`).
    fn emit_control_stmt_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::StmtFor(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.target.as_ref(), Field::Target);
            self.sink
                .emit_expr(p, s, o, stmt.iter.as_ref(), Field::Iter);
            self.emit_stmts(&stmt.body, Field::Body);
            self.emit_stmts(&stmt.orelse, Field::Orelse);
        } else if let AnyNodeRef::StmtWhile(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.test.as_ref(), Field::Test);
            self.emit_stmts(&stmt.body, Field::Body);
            self.emit_stmts(&stmt.orelse, Field::Orelse);
        } else if let AnyNodeRef::StmtIf(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.test.as_ref(), Field::Test);
            self.emit_stmts(&stmt.body, Field::Body);
            for clause in &stmt.elif_else_clauses {
                self.emit_branch(
                    AnyNodeRef::ElifElseClause(clause),
                    Field::Orelse,
                    const { syntax_types::kind_bits(Kind::Extra(Extra::ElifElseClause)) },
                );
            }
        } else if let AnyNodeRef::ElifElseClause(clause) = p {
            if let Some(test) = &clause.test {
                self.sink.emit_expr(p, s, o, test, Field::Test);
            }
            self.emit_stmts(&clause.body, Field::Body);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for `with`, `with_item`, `match`, and `match_case` productions.
    fn emit_with_and_match_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::StmtWith(stmt) = p {
            for item in &stmt.items {
                self.sink
                    .emit(p, s, o, AnyNodeRef::WithItem(item), Field::Items);
            }
            self.emit_stmts(&stmt.body, Field::Body);
        } else if let AnyNodeRef::WithItem(item) = p {
            self.sink
                .emit_expr(p, s, o, &item.context_expr, Field::ContextExpr);
            if let Some(vars) = &item.optional_vars {
                self.sink
                    .emit_expr(p, s, o, vars.as_ref(), Field::OptionalVars);
            }
        } else if let AnyNodeRef::StmtMatch(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.subject.as_ref(), Field::Subject);
            for case in &stmt.cases {
                self.sink
                    .emit(p, s, o, AnyNodeRef::MatchCase(case), Field::Cases);
            }
        } else if let AnyNodeRef::MatchCase(case) = p {
            self.sink
                .emit(p, s, o, AnyNodeRef::from(&case.pattern), Field::Pattern);
            if let Some(guard) = &case.guard {
                self.sink.emit_expr(p, s, o, guard.as_ref(), Field::Guard);
            }
            self.emit_stmts(&case.body, Field::Body);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for exception and assert statements.
    fn emit_misc_stmt_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::StmtRaise(stmt) = p {
            if let Some(exc) = &stmt.exc {
                self.sink.emit_expr(p, s, o, exc.as_ref(), Field::Exc);
            }
            if let Some(cause) = &stmt.cause {
                self.sink.emit_expr(p, s, o, cause.as_ref(), Field::Cause);
            }
        } else if let AnyNodeRef::StmtTry(stmt) = p {
            self.emit_stmts(&stmt.body, Field::Body);
            for handler in &stmt.handlers {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(handler), Field::Handlers);
            }
            self.emit_stmts(&stmt.orelse, Field::Orelse);
            self.emit_stmts(&stmt.finalbody, Field::Finalbody);
        } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = p {
            if let Some(ty) = &handler.type_ {
                self.sink.emit_expr(p, s, o, ty.as_ref(), Field::Type);
            }
            if let Some(name) = &handler.name {
                self.sink.emit_ident(p, s, o, name, Field::Name);
            }
            self.emit_stmts(&handler.body, Field::Body);
        } else if let AnyNodeRef::StmtAssert(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.test.as_ref(), Field::Test);
            if let Some(msg) = &stmt.msg {
                self.sink.emit_expr(p, s, o, msg.as_ref(), Field::Msg);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for import, alias, global/nonlocal, and expression statements.
    fn emit_import_and_scope_stmt_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::StmtImport(stmt) = p {
            for alias in &stmt.names {
                self.sink
                    .emit(p, s, o, AnyNodeRef::Alias(alias), Field::Names);
            }
        } else if let AnyNodeRef::StmtImportFrom(stmt) = p {
            if let Some(module) = &stmt.module {
                self.sink.emit_ident(p, s, o, module, Field::Module);
            }
            for alias in &stmt.names {
                self.sink
                    .emit(p, s, o, AnyNodeRef::Alias(alias), Field::Names);
            }
        } else if let AnyNodeRef::Alias(alias) = p {
            self.sink.emit_ident(p, s, o, &alias.name, Field::Name);
            if let Some(asname) = &alias.asname {
                self.sink.emit_ident(p, s, o, asname, Field::Asname);
            }
        } else if let AnyNodeRef::StmtGlobal(stmt) = p {
            for name in &stmt.names {
                self.sink.emit_ident(p, s, o, name, Field::Names);
            }
        } else if let AnyNodeRef::StmtNonlocal(stmt) = p {
            for name in &stmt.names {
                self.sink.emit_ident(p, s, o, name, Field::Names);
            }
        } else if let AnyNodeRef::StmtExpr(stmt) = p {
            self.sink
                .emit_expr(p, s, o, stmt.value.as_ref(), Field::Value);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for decorators and type parameters.
    fn emit_param_and_arg_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::Decorator(dec) = p {
            self.sink.emit_expr(p, s, o, &dec.expression, Field::None);
        } else if let AnyNodeRef::TypeParams(tp) = p {
            for param in &tp.type_params {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(param), Field::None);
            }
        } else if let AnyNodeRef::TypeParamTypeVar(tp) = p {
            self.sink.emit_ident(p, s, o, &tp.name, Field::Name);
            if let Some(bound) = &tp.bound {
                self.sink.emit_expr(p, s, o, bound.as_ref(), Field::Bound);
            }
            if let Some(default) = &tp.default {
                self.sink
                    .emit_expr(p, s, o, default.as_ref(), Field::DefaultValue);
            }
        } else if let AnyNodeRef::TypeParamTypeVarTuple(tp) = p {
            self.sink.emit_ident(p, s, o, &tp.name, Field::Name);
            if let Some(default) = &tp.default {
                self.sink
                    .emit_expr(p, s, o, default.as_ref(), Field::DefaultValue);
            }
        } else if let AnyNodeRef::TypeParamParamSpec(tp) = p {
            self.sink.emit_ident(p, s, o, &tp.name, Field::Name);
            if let Some(default) = &tp.default {
                self.sink
                    .emit_expr(p, s, o, default.as_ref(), Field::DefaultValue);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for function parameter lists (`Parameters`).
    fn emit_parameters_children(&mut self) -> Flag {
        let AnyNodeRef::Parameters(params) = self.parent_ast else {
            return Flag::Lowered;
        };
        let pwd_kind = const { syntax_types::kind_bits(Kind::Extra(Extra::ParameterWithDefault)) };
        let arg_kind = const { syntax_types::kind_bits(Kind::Node(Node::Arg)) };
        for param in &params.posonlyargs {
            self.emit_branch(
                AnyNodeRef::ParameterWithDefault(param),
                Field::Posonlyargs,
                pwd_kind,
            );
        }
        for param in &params.args {
            self.emit_branch(
                AnyNodeRef::ParameterWithDefault(param),
                Field::Args,
                pwd_kind,
            );
        }
        if let Some(vararg) = &params.vararg {
            self.emit_branch(
                AnyNodeRef::Parameter(vararg.as_ref()),
                Field::Vararg,
                arg_kind,
            );
        }
        for param in &params.kwonlyargs {
            self.emit_branch(
                AnyNodeRef::ParameterWithDefault(param),
                Field::Kwonlyargs,
                pwd_kind,
            );
        }
        if let Some(kwarg) = &params.kwarg {
            self.emit_branch(
                AnyNodeRef::Parameter(kwarg.as_ref()),
                Field::Kwarg,
                arg_kind,
            );
        }
        Flag::Raised
    }

    /// Emit direct children for individual parameters, call arguments, and keyword arguments.
    fn emit_call_param_children(&mut self, parent: PyNode<'ast>) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::ParameterWithDefault(param) = p {
            self.emit_branch(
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
                self.sink.emit_expr(p, s, o, default.as_ref(), defaults);
            }
        } else if let AnyNodeRef::Parameter(param) = p {
            self.sink.emit_ident(p, s, o, &param.name, Field::Arg);
            if let Some(ann) = &param.annotation {
                self.sink
                    .emit_expr(p, s, o, ann.as_ref(), Field::Annotation);
            }
        } else if let AnyNodeRef::Arguments(args) = p {
            let positional =
                if matches!(parent.parent, ParentNode::Node(AnyNodeRef::StmtClassDef(_))) {
                    Field::Bases
                } else {
                    Field::Args
                };
            for arg in args.iter_source_order() {
                match arg {
                    ArgOrKeyword::Arg(expr) => {
                        self.sink.emit_expr(p, s, o, expr, positional);
                    }
                    ArgOrKeyword::Keyword(kw) => {
                        self.emit_branch(
                            AnyNodeRef::Keyword(kw),
                            Field::Keywords,
                            const { syntax_types::kind_bits(Kind::Node(Node::Keyword)) },
                        );
                    }
                }
            }
        } else if let AnyNodeRef::Keyword(kw) = p {
            if let Some(arg) = &kw.arg {
                self.sink.emit_ident(p, s, o, arg, Field::Arg);
            }
            self.sink.emit_expr(p, s, o, &kw.value, Field::Value);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for string, bytes, f-string, and t-string literals.
    fn emit_string_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::ExprStringLiteral(expr) = p {
            let kind = const { syntax_types::kind_bits(Kind::Extra(Extra::StringPart)) };
            for part in &expr.value {
                self.sink.emit_known(KnownEmit {
                    parent_ast: p,
                    child_strings: s,
                    origin: o,
                    ast: AnyNodeRef::StringLiteral(part),
                    field: Field::Value,
                    kind,
                    leaf: Flag::Raised,
                });
            }
        } else if let AnyNodeRef::ExprBytesLiteral(expr) = p {
            let kind = const { syntax_types::kind_bits(Kind::Extra(Extra::BytesPart)) };
            for part in &expr.value {
                self.sink.emit_known(KnownEmit {
                    parent_ast: p,
                    child_strings: s,
                    origin: o,
                    ast: AnyNodeRef::BytesLiteral(part),
                    field: Field::Value,
                    kind,
                    leaf: Flag::Raised,
                });
            }
        } else if let AnyNodeRef::ExprFString(expr) = p {
            for part in &expr.value {
                match part {
                    FStringPartRef::Literal(lit) => {
                        self.sink
                            .emit(p, s, o, AnyNodeRef::StringLiteral(lit), Field::Values);
                    }
                    FStringPartRef::FString(fstr) => {
                        self.sink
                            .emit(p, s, o, AnyNodeRef::FString(fstr), Field::None);
                    }
                }
            }
        } else if let AnyNodeRef::ExprTString(expr) = p {
            for tstr in &expr.value {
                self.sink
                    .emit(p, s, o, AnyNodeRef::TString(tstr), Field::None);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for interpolated string bodies and elements.
    fn emit_interpolated_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::FString(expr) = p {
            for element in &expr.elements {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(element), Field::Values);
            }
        } else if let AnyNodeRef::TString(expr) = p {
            for element in &expr.elements {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(element), Field::Values);
            }
        } else if let AnyNodeRef::InterpolatedStringFormatSpec(expr) = p {
            for element in &expr.elements {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(element), Field::Values);
            }
        } else if let AnyNodeRef::InterpolatedElement(element) = p {
            self.sink
                .emit_expr(p, s, o, element.expression.as_ref(), Field::Value);
            if let Some(spec) = &element.format_spec {
                self.sink.emit(
                    p,
                    s,
                    o,
                    AnyNodeRef::InterpolatedStringFormatSpec(spec.as_ref()),
                    Field::FormatSpec,
                );
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for structural pattern-matching AST nodes.
    fn emit_pattern_children(&mut self) -> Flag {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::PatternMatchValue(pat) = p {
            self.sink
                .emit_expr(p, s, o, pat.value.as_ref(), Field::Value);
        } else if let AnyNodeRef::PatternMatchClass(pat) = p {
            self.sink.emit_expr(p, s, o, pat.cls.as_ref(), Field::Cls);
            self.sink.emit(
                p,
                s,
                o,
                AnyNodeRef::PatternArguments(&pat.arguments),
                Field::None,
            );
        } else if let AnyNodeRef::PatternArguments(args) = p {
            for item in args.iter_source_order() {
                match item {
                    PatternOrKeyword::Pattern(pat) => {
                        self.sink
                            .emit(p, s, o, AnyNodeRef::from(pat), Field::Patterns);
                    }
                    PatternOrKeyword::Keyword(kw) => {
                        self.sink
                            .emit(p, s, o, AnyNodeRef::PatternKeyword(kw), Field::None);
                    }
                }
            }
        } else if let AnyNodeRef::PatternKeyword(kw) = p {
            self.sink.emit_ident(p, s, o, &kw.attr, Field::KwdAttrs);
            self.sink
                .emit(p, s, o, AnyNodeRef::from(&kw.pattern), Field::KwdPatterns);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Emit direct children for sequence, mapping, or, as, and star match patterns.
    fn emit_compound_pattern_children(&mut self) {
        let (p, s, o) = (self.parent_ast, self.strings, self.origin);
        if let AnyNodeRef::PatternMatchOr(pat) = p {
            for item in &pat.patterns {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(item), Field::Patterns);
            }
        } else if let AnyNodeRef::PatternMatchSequence(pat) = p {
            for item in &pat.patterns {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(item), Field::Patterns);
            }
        } else if let AnyNodeRef::PatternMatchMapping(pat) = p {
            let mut rest = pat.rest.as_ref();
            for (key, value) in pat.keys.iter().zip(&pat.patterns) {
                if let Some(rest_ident) = rest
                    && rest_ident.start() < key.start()
                {
                    self.sink.emit_ident(p, s, o, rest_ident, Field::Rest);
                    rest = None;
                }
                self.sink.emit_expr(p, s, o, key, Field::Keys);
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(value), Field::Patterns);
            }
            if let Some(rest_ident) = rest {
                self.sink.emit_ident(p, s, o, rest_ident, Field::Rest);
            }
        } else if let AnyNodeRef::PatternMatchAs(pat) = p {
            if let Some(inner) = &pat.pattern {
                self.sink
                    .emit(p, s, o, AnyNodeRef::from(inner.as_ref()), Field::Pattern);
            }
            if let Some(name) = &pat.name {
                self.sink.emit_ident(p, s, o, name, Field::Name);
            }
        } else if let AnyNodeRef::PatternMatchStar(pat) = p {
            if let Some(name) = &pat.name {
                self.sink.emit_ident(p, s, o, name, Field::Name);
            }
        } else {
            // Leaf or statement variants carry no expression/pattern children here.
        }
    }
}

/// Emit direct child productions of `parent` into `sink` in exact source order.
#[inline]
pub(super) fn emit_children<'ast>(parent: PyNode<'ast>, sink: &mut ChildSink<'_, 'ast>) {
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
    let mut ctx = ChildEmitCtx {
        parent_ast,
        strings,
        origin,
        sink,
    };
    if ctx.emit_decl_children() == Flag::Raised
        || ctx.emit_assign_stmt_children() == Flag::Raised
        || ctx.emit_control_stmt_children() == Flag::Raised
        || ctx.emit_with_and_match_children() == Flag::Raised
        || ctx.emit_misc_stmt_children() == Flag::Raised
        || ctx.emit_import_and_scope_stmt_children() == Flag::Raised
        || ctx.emit_param_and_arg_children() == Flag::Raised
        || ctx.emit_parameters_children() == Flag::Raised
        || ctx.emit_call_param_children(parent) == Flag::Raised
        || ctx.emit_expr_children() == Flag::Raised
        || ctx.emit_string_children() == Flag::Raised
        || ctx.emit_interpolated_children() == Flag::Raised
        || ctx.emit_pattern_children() == Flag::Raised
    {
        return;
    }
    ctx.emit_compound_pattern_children();
}
