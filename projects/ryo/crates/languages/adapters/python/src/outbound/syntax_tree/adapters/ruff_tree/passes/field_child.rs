//! Zero-alloc singleton field-child lookup for `ruff_tree`.

use super::super::schemas;
use super::super::types::{AnnotationOrigin, KnownEmit, ParentNode, PyNode, StringContext};
use super::children;
use super::children_expr::ChildEmit;
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword, Expr, Identifier};
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_language::{FieldCode, Flag};

/// Zero-alloc sink capturing at most one matching direct field child.
struct SingleFieldSink<'ast> {
    /// Target vocabulary field code to match.
    wanted: FieldCode,
    /// Accumulated singleton-or-multiple lookup result.
    found: FieldChild<PyNode<'ast>>,
}

impl<'ast> ChildEmit<'ast> for SingleFieldSink<'ast> {
    #[inline]
    fn emit(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ast: AnyNodeRef<'ast>,
        field: Field,
    ) {
        let field_code = FieldCode::from(field);
        if field_code != self.wanted {
            return;
        }
        self.found = match self.found {
            FieldChild::Absent => FieldChild::Single(PyNode {
                ast,
                parent: ParentNode::Node(parent_ast),
                kind: schemas::node_kind_bits(ast, child_strings),
                field,
                field_code,
                strings: child_strings,
                origin,
            }),
            FieldChild::Single(_) | FieldChild::Multiple => FieldChild::Multiple,
        };
    }

    #[inline]
    fn emit_known(&mut self, child: KnownEmit<'ast>) {
        if FieldCode::from(child.field) != self.wanted {
            return;
        }
        self.found = match self.found {
            FieldChild::Absent => FieldChild::Single(child.into_py_node()),
            FieldChild::Single(_) | FieldChild::Multiple => FieldChild::Multiple,
        };
    }

    #[inline]
    fn emit_ident(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        ident: &'ast Identifier,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::Identifier(ident),
            field,
        );
    }

    #[inline]
    fn emit_expr(
        &mut self,
        parent_ast: AnyNodeRef<'ast>,
        child_strings: StringContext,
        origin: AnnotationOrigin,
        expr: &'ast Expr,
        field: Field,
    ) {
        self.emit(
            parent_ast,
            child_strings,
            origin,
            AnyNodeRef::from(expr),
            field,
        );
    }
}

/// Outcome of inspecting a node's singleton field slot without allocating.
enum SlotLookup<'ast> {
    /// Singleton field directly resolved (either present or known absent).
    Resolved(FieldChild<PyNode<'ast>>),
    /// Field is multi-valued or composite; inspect via `children::emit_children`.
    Multi,
}

/// Build a `FieldChild::Single` when `field` matches `wanted`.
#[inline]
fn match_single<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    ast: AnyNodeRef<'ast>,
    field: Field,
) -> FieldChild<PyNode<'ast>> {
    let code = FieldCode::from(field);
    if code == wanted {
        FieldChild::Single(PyNode {
            ast,
            parent: ParentNode::Node(parent.ast),
            kind: schemas::node_kind_bits(ast, parent.strings),
            field,
            field_code: code,
            strings: parent.strings,
            origin: parent.origin,
        })
    } else {
        FieldChild::Absent
    }
}

/// Return `SlotLookup::Resolved` when `field` matches `wanted`, otherwise `SlotLookup::Multi`.
#[inline]
fn check_slot<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    ast: AnyNodeRef<'ast>,
    field: Field,
) -> SlotLookup<'ast> {
    let code = FieldCode::from(field);
    if code == wanted {
        SlotLookup::Resolved(FieldChild::Single(PyNode {
            ast,
            parent: ParentNode::Node(parent.ast),
            kind: schemas::node_kind_bits(ast, parent.strings),
            field,
            field_code: code,
            strings: parent.strings,
            origin: parent.origin,
        }))
    } else {
        SlotLookup::Multi
    }
}

/// Resolve a singleton field from an optional slice of AST items.
#[inline]
fn single_slice<'ast, T>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
    items: &'ast [T],
    field: Field,
    to_ref: impl FnOnce(&'ast T) -> AnyNodeRef<'ast>,
) -> SlotLookup<'ast> {
    let code = FieldCode::from(field);
    if code != wanted {
        return SlotLookup::Resolved(FieldChild::Absent);
    }
    match items {
        [] => SlotLookup::Resolved(FieldChild::Absent),
        [only] => {
            let ast = to_ref(only);
            SlotLookup::Resolved(FieldChild::Single(PyNode {
                ast,
                parent: ParentNode::Node(parent.ast),
                kind: schemas::node_kind_bits(ast, parent.strings),
                field,
                field_code: code,
                strings: parent.strings,
                origin: parent.origin,
            }))
        }
        _ => SlotLookup::Resolved(FieldChild::Multiple),
    }
}

/// Singleton field lookup for assignment, return, expression, and container nodes.
fn try_assign_and_container_slot<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::ModExpression(module) = parent.ast {
        single(AnyNodeRef::from(module.body.as_ref()), Field::Body)
    } else if let AnyNodeRef::StmtReturn(stmt) = parent.ast {
        match &stmt.value {
            Some(val) => single(AnyNodeRef::from(val.as_ref()), Field::Value),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::StmtExpr(stmt) = parent.ast {
        single(AnyNodeRef::from(stmt.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::StmtAugAssign(stmt) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(stmt.target.as_ref()),
            Field::Target,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(stmt.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::StmtAnnAssign(stmt) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(stmt.target.as_ref()),
            Field::Target,
        ) {
            return SlotLookup::Resolved(hit);
        }
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(stmt.annotation.as_ref()),
            Field::Annotation,
        ) {
            return SlotLookup::Resolved(hit);
        }
        match &stmt.value {
            Some(val) => single(AnyNodeRef::from(val.as_ref()), Field::Value),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::StmtAssign(stmt) = parent.ast {
        if FieldCode::from(Field::Value) == wanted {
            single(AnyNodeRef::from(stmt.value.as_ref()), Field::Value)
        } else {
            single_slice(
                parent,
                wanted,
                &stmt.targets,
                Field::Targets,
                AnyNodeRef::from,
            )
        }
    } else if let AnyNodeRef::ExprDict(dict) = parent.ast {
        if FieldCode::from(Field::Keys) == wanted {
            let mut found = FieldChild::Absent;
            for item in &dict.items {
                if let Some(key) = &item.key {
                    match found {
                        FieldChild::Absent => {
                            found =
                                match_single(parent, wanted, AnyNodeRef::from(key), Field::Keys);
                        }
                        FieldChild::Single(_) | FieldChild::Multiple => {
                            return SlotLookup::Resolved(FieldChild::Multiple);
                        }
                    }
                }
            }
            SlotLookup::Resolved(found)
        } else {
            single_slice(parent, wanted, &dict.items, Field::Values, |item| {
                AnyNodeRef::from(&item.value)
            })
        }
    } else if let AnyNodeRef::ExprTuple(expr) = parent.ast {
        single_slice(parent, wanted, &expr.elts, Field::Elts, AnyNodeRef::from)
    } else if let AnyNodeRef::ExprList(expr) = parent.ast {
        single_slice(parent, wanted, &expr.elts, Field::Elts, AnyNodeRef::from)
    } else if let AnyNodeRef::ExprSet(expr) = parent.ast {
        single_slice(parent, wanted, &expr.elts, Field::Elts, AnyNodeRef::from)
    } else if let AnyNodeRef::ExprBoolOp(expr) = parent.ast {
        single_slice(
            parent,
            wanted,
            &expr.values,
            Field::Values,
            AnyNodeRef::from,
        )
    } else {
        SlotLookup::Multi
    }
}

/// Singleton field lookup for declarations, imports, parameters, and call arguments.
fn try_decl_and_param_slot<'ast>(parent: PyNode<'ast>, wanted: FieldCode) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::ParameterWithDefault(param) = parent.ast {
        let defaults = if parent.field == Field::Kwonlyargs {
            Field::KwDefaults
        } else {
            Field::Defaults
        };
        if FieldCode::from(defaults) == wanted {
            match &param.default {
                Some(def) => single(AnyNodeRef::from(def.as_ref()), defaults),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else if FieldCode::from(parent.field) == wanted {
            single(AnyNodeRef::Parameter(&param.parameter), parent.field)
        } else {
            SlotLookup::Resolved(FieldChild::Absent)
        }
    } else if let AnyNodeRef::Arguments(args) = parent.ast {
        let positional = if matches!(parent.parent, ParentNode::Node(AnyNodeRef::StmtClassDef(_))) {
            Field::Bases
        } else {
            Field::Args
        };
        if FieldCode::from(positional) == wanted {
            let mut found = FieldChild::Absent;
            for arg in args.iter_source_order() {
                if let ArgOrKeyword::Arg(expr) = arg {
                    match found {
                        FieldChild::Absent => {
                            found =
                                match_single(parent, wanted, AnyNodeRef::from(expr), positional);
                        }
                        FieldChild::Single(_) | FieldChild::Multiple => {
                            return SlotLookup::Resolved(FieldChild::Multiple);
                        }
                    }
                }
            }
            SlotLookup::Resolved(found)
        } else {
            single_slice(
                parent,
                wanted,
                &args.keywords,
                Field::Keywords,
                AnyNodeRef::Keyword,
            )
        }
    } else {
        SlotLookup::Multi
    }
}

/// Singleton field lookup for function/class definitions and import statements.
fn try_def_and_import_slot<'ast>(parent: PyNode<'ast>, wanted: FieldCode) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::StmtFunctionDef(func) = parent.ast {
        if FieldCode::from(Field::Name) == wanted {
            single(AnyNodeRef::Identifier(&func.name), Field::Name)
        } else if FieldCode::from(Field::Args) == wanted {
            single(
                AnyNodeRef::Parameters(func.parameters.as_ref()),
                Field::Args,
            )
        } else if FieldCode::from(Field::Returns) == wanted {
            match &func.returns {
                Some(ret) => single(AnyNodeRef::from(ret.as_ref()), Field::Returns),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else if FieldCode::from(Field::TypeParams) == wanted {
            match &func.type_params {
                Some(tp) => single(AnyNodeRef::TypeParams(tp.as_ref()), Field::TypeParams),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else if FieldCode::from(Field::DecoratorList) == wanted {
            single_slice(
                parent,
                wanted,
                &func.decorator_list,
                Field::DecoratorList,
                AnyNodeRef::Decorator,
            )
        } else {
            SlotLookup::Multi
        }
    } else if let AnyNodeRef::StmtClassDef(cls) = parent.ast {
        if FieldCode::from(Field::Name) == wanted {
            single(AnyNodeRef::Identifier(&cls.name), Field::Name)
        } else if FieldCode::from(Field::TypeParams) == wanted {
            match &cls.type_params {
                Some(tp) => single(AnyNodeRef::TypeParams(tp.as_ref()), Field::TypeParams),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else if FieldCode::from(Field::DecoratorList) == wanted {
            single_slice(
                parent,
                wanted,
                &cls.decorator_list,
                Field::DecoratorList,
                AnyNodeRef::Decorator,
            )
        } else {
            SlotLookup::Multi
        }
    } else if let AnyNodeRef::StmtImport(stmt) = parent.ast {
        single_slice(parent, wanted, &stmt.names, Field::Names, AnyNodeRef::Alias)
    } else if let AnyNodeRef::StmtImportFrom(stmt) = parent.ast {
        if FieldCode::from(Field::Module) == wanted {
            match &stmt.module {
                Some(module) => single(AnyNodeRef::Identifier(module), Field::Module),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else {
            single_slice(parent, wanted, &stmt.names, Field::Names, AnyNodeRef::Alias)
        }
    } else {
        SlotLookup::Multi
    }
}

/// Singleton field lookup for control-flow statements, aliases, parameters, keywords, and decorators.
fn try_stmt_and_header_slot<'ast>(parent: PyNode<'ast>, wanted: FieldCode) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::StmtFor(stmt) = parent.ast {
        if FieldCode::from(Field::Target) == wanted {
            single(AnyNodeRef::from(stmt.target.as_ref()), Field::Target)
        } else if FieldCode::from(Field::Iter) == wanted {
            single(AnyNodeRef::from(stmt.iter.as_ref()), Field::Iter)
        } else {
            SlotLookup::Multi
        }
    } else if let AnyNodeRef::StmtWhile(stmt) = parent.ast {
        if FieldCode::from(Field::Test) == wanted {
            single(AnyNodeRef::from(stmt.test.as_ref()), Field::Test)
        } else {
            SlotLookup::Multi
        }
    } else if let AnyNodeRef::StmtIf(stmt) = parent.ast {
        if FieldCode::from(Field::Test) == wanted {
            single(AnyNodeRef::from(stmt.test.as_ref()), Field::Test)
        } else {
            SlotLookup::Multi
        }
    } else if let AnyNodeRef::ElifElseClause(clause) = parent.ast {
        if FieldCode::from(Field::Test) == wanted {
            match &clause.test {
                Some(test) => single(AnyNodeRef::from(test), Field::Test),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else {
            SlotLookup::Multi
        }
    } else if let AnyNodeRef::WithItem(item) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(&item.context_expr),
            Field::ContextExpr,
        ) {
            return SlotLookup::Resolved(hit);
        }
        match &item.optional_vars {
            Some(vars) => single(AnyNodeRef::from(vars.as_ref()), Field::OptionalVars),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::StmtRaise(stmt) = parent.ast {
        if let Some(exc) = &stmt.exc
            && let SlotLookup::Resolved(hit) =
                check_slot(parent, wanted, AnyNodeRef::from(exc.as_ref()), Field::Exc)
        {
            return SlotLookup::Resolved(hit);
        }
        match &stmt.cause {
            Some(cause) => single(AnyNodeRef::from(cause.as_ref()), Field::Cause),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::StmtAssert(stmt) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(stmt.test.as_ref()),
            Field::Test,
        ) {
            return SlotLookup::Resolved(hit);
        }
        match &stmt.msg {
            Some(msg) => single(AnyNodeRef::from(msg.as_ref()), Field::Msg),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else {
        SlotLookup::Multi
    }
}

/// Singleton field lookup for alias, parameter, keyword, and decorator headers.
fn try_header_item_slot<'ast>(parent: PyNode<'ast>, wanted: FieldCode) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::Alias(alias) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::Identifier(&alias.name),
            Field::Name,
        ) {
            return SlotLookup::Resolved(hit);
        }
        match &alias.asname {
            Some(asname) => single(AnyNodeRef::Identifier(asname), Field::Asname),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::Parameter(param) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::Identifier(&param.name),
            Field::Arg,
        ) {
            return SlotLookup::Resolved(hit);
        }
        match &param.annotation {
            Some(ann) => single(AnyNodeRef::from(ann.as_ref()), Field::Annotation),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::Keyword(kw) = parent.ast {
        if let Some(arg) = &kw.arg
            && let SlotLookup::Resolved(hit) =
                check_slot(parent, wanted, AnyNodeRef::Identifier(arg), Field::Arg)
        {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(&kw.value), Field::Value)
    } else if let AnyNodeRef::Decorator(dec) = parent.ast {
        single(AnyNodeRef::from(&dec.expression), Field::None)
    } else {
        SlotLookup::Multi
    }
}

/// Singleton field lookup for operator, call, attribute, subscript, and conditional expressions.
fn try_expr_slot<'ast>(parent: PyNode<'ast>, wanted: FieldCode) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::ExprBinOp(expr) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(expr.left.as_ref()),
            Field::Left,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(expr.right.as_ref()), Field::Right)
    } else if let AnyNodeRef::ExprUnaryOp(expr) = parent.ast {
        single(AnyNodeRef::from(expr.operand.as_ref()), Field::Operand)
    } else if let AnyNodeRef::ExprNamed(expr) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(expr.target.as_ref()),
            Field::Target,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(expr.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::ExprAttribute(expr) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(expr.value.as_ref()),
            Field::Value,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::Identifier(&expr.attr), Field::Attr)
    } else if let AnyNodeRef::ExprSubscript(expr) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(expr.value.as_ref()),
            Field::Value,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(expr.slice.as_ref()), Field::Slice)
    } else if let AnyNodeRef::ExprCall(expr) = parent.ast {
        if FieldCode::from(Field::Func) == wanted {
            single(AnyNodeRef::from(expr.func.as_ref()), Field::Func)
        } else {
            single(AnyNodeRef::Arguments(&expr.arguments), Field::None)
        }
    } else if let AnyNodeRef::ExprIf(expr) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(expr.body.as_ref()),
            Field::Body,
        ) {
            return SlotLookup::Resolved(hit);
        }
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(expr.test.as_ref()),
            Field::Test,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(expr.orelse.as_ref()), Field::Orelse)
    } else if let AnyNodeRef::ExprCompare(expr) = parent.ast {
        if FieldCode::from(Field::Left) == wanted {
            match expr.operands.first() {
                Some(first) => single(AnyNodeRef::from(first), Field::Left),
                None => SlotLookup::Resolved(FieldChild::Absent),
            }
        } else {
            SlotLookup::Multi
        }
    } else {
        SlotLookup::Multi
    }
}

/// Singleton field lookup for lambda, await/yield, slice, starred, and match pattern nodes.
fn try_tail_expr_and_pattern_slot<'ast>(
    parent: PyNode<'ast>,
    wanted: FieldCode,
) -> SlotLookup<'ast> {
    let single = |ast: AnyNodeRef<'ast>, field: Field| {
        SlotLookup::Resolved(match_single(parent, wanted, ast, field))
    };
    if let AnyNodeRef::ExprLambda(expr) = parent.ast {
        if let Some(params) = &expr.parameters
            && let SlotLookup::Resolved(hit) = check_slot(
                parent,
                wanted,
                AnyNodeRef::Parameters(params.as_ref()),
                Field::Args,
            )
        {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(expr.body.as_ref()), Field::Body)
    } else if let AnyNodeRef::ExprAwait(expr) = parent.ast {
        single(AnyNodeRef::from(expr.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::ExprYieldFrom(expr) = parent.ast {
        single(AnyNodeRef::from(expr.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::ExprStarred(expr) = parent.ast {
        single(AnyNodeRef::from(expr.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::ExprYield(expr) = parent.ast {
        match &expr.value {
            Some(val) => single(AnyNodeRef::from(val.as_ref()), Field::Value),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::ExprSlice(expr) = parent.ast {
        if let Some(lower) = &expr.lower
            && let SlotLookup::Resolved(hit) = check_slot(
                parent,
                wanted,
                AnyNodeRef::from(lower.as_ref()),
                Field::Lower,
            )
        {
            return SlotLookup::Resolved(hit);
        }
        if let Some(upper) = &expr.upper
            && let SlotLookup::Resolved(hit) = check_slot(
                parent,
                wanted,
                AnyNodeRef::from(upper.as_ref()),
                Field::Upper,
            )
        {
            return SlotLookup::Resolved(hit);
        }
        match &expr.step {
            Some(step) => single(AnyNodeRef::from(step.as_ref()), Field::Step),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::PatternMatchValue(pat) = parent.ast {
        single(AnyNodeRef::from(pat.value.as_ref()), Field::Value)
    } else if let AnyNodeRef::PatternMatchClass(pat) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::from(pat.cls.as_ref()),
            Field::Cls,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::PatternArguments(&pat.arguments), Field::None)
    } else if let AnyNodeRef::PatternKeyword(kw) = parent.ast {
        if let SlotLookup::Resolved(hit) = check_slot(
            parent,
            wanted,
            AnyNodeRef::Identifier(&kw.attr),
            Field::KwdAttrs,
        ) {
            return SlotLookup::Resolved(hit);
        }
        single(AnyNodeRef::from(&kw.pattern), Field::KwdPatterns)
    } else if let AnyNodeRef::PatternMatchAs(pat) = parent.ast {
        if let Some(inner) = &pat.pattern
            && let SlotLookup::Resolved(hit) = check_slot(
                parent,
                wanted,
                AnyNodeRef::from(inner.as_ref()),
                Field::Pattern,
            )
        {
            return SlotLookup::Resolved(hit);
        }
        match &pat.name {
            Some(name) => single(AnyNodeRef::Identifier(name), Field::Name),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else if let AnyNodeRef::PatternMatchStar(pat) = parent.ast {
        match &pat.name {
            Some(name) => single(AnyNodeRef::Identifier(name), Field::Name),
            None => SlotLookup::Resolved(FieldChild::Absent),
        }
    } else {
        SlotLookup::Multi
    }
}

/// Resolve a singleton direct child production occupying `wanted` without allocating buffers.
#[inline]
pub(in super::super) fn single_field_child(
    parent: PyNode<'_>,
    wanted: FieldCode,
) -> FieldChild<PyNode<'_>> {
    if schemas::is_leaf(parent.ast) == Flag::Raised {
        return FieldChild::Absent;
    }
    if let SlotLookup::Resolved(hit) = try_assign_and_container_slot(parent, wanted) {
        return hit;
    }
    if let SlotLookup::Resolved(hit) = try_decl_and_param_slot(parent, wanted) {
        return hit;
    }
    if let SlotLookup::Resolved(hit) = try_def_and_import_slot(parent, wanted) {
        return hit;
    }
    if let SlotLookup::Resolved(hit) = try_stmt_and_header_slot(parent, wanted) {
        return hit;
    }
    if let SlotLookup::Resolved(hit) = try_header_item_slot(parent, wanted) {
        return hit;
    }
    if let SlotLookup::Resolved(hit) = try_expr_slot(parent, wanted) {
        return hit;
    }
    if let SlotLookup::Resolved(hit) = try_tail_expr_and_pattern_slot(parent, wanted) {
        return hit;
    }
    let mut sink = SingleFieldSink {
        wanted,
        found: FieldChild::Absent,
    };
    children::emit_children(parent, &mut sink);
    sink.found
}
