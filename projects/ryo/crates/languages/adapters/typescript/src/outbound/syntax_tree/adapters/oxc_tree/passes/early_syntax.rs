//! Pure-AST ECMAScript/TypeScript early syntax diagnostics without building `oxc_semantic`.
//!
//! Checks non-parser early syntax errors (`with` in strict mode/TypeScript, duplicate class
//! members, and strict-mode duplicate formal parameters) iteratively with zero `Scoping`,
//! `SymbolTable`, `AstNodes`, or `ControlFlowGraph` construction.

use super::super::schemas;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, BindingPattern, ChainElement, Class, ClassBody, ClassElement,
    Declaration, ExportDefaultDeclarationKind, Expression, ForStatementInit, FormalParameters,
    Function, MethodDefinitionKind, ObjectPropertyKind, Program, Statement,
    TSModuleDeclarationBody,
};
use oxc_span::{GetSpan as _, SourceType, Span};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{ByteSpan, Flag, Offset};
use std::borrow::Cow;

/// Class member kind for ECMAScript/TypeScript duplicate-element validation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    /// Regular class method.
    Method,
    /// Class getter (`get foo()`).
    Getter,
    /// Class setter (`set foo(v)`).
    Setter,
    /// Class field property.
    Property,
    /// Auto-accessor property.
    Accessor,
}

impl MemberKind {
    /// Whether this member is a getter or setter accessor method.
    #[inline]
    const fn is_getter_or_setter(self) -> Flag {
        if matches!(self, Self::Getter | Self::Setter) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Recorded class element identity used to detect duplicate class members.
#[derive(Clone, Copy)]
struct RecordedElement {
    /// Key span reported on redeclaration.
    span: Span,
    /// Whether the element has the `static` modifier.
    is_static: Flag,
    /// Whether the element key is a `#private` identifier.
    is_private: Flag,
    /// Element kind (`Method`, `Getter`, `Setter`, `Property`, `Accessor`).
    kind: MemberKind,
}

/// Outcome of classifying one `ClassElement` for duplicate-member checking.
enum ClassifiedElement<'a> {
    /// Element does not participate in duplicate-member tracking (constructor, overload, index sig).
    Skip,
    /// Named element participating in duplicate-member tracking.
    Named(Cow<'a, str>, RecordedElement),
}

/// Strictness context carried in iterative traversal tasks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptStrictness {
    /// Non-strict script code.
    Sloppy,
    /// Strict-mode JavaScript or module/class body.
    Strict,
}

/// Explicit stack frame for iterative early-syntax traversal (stack-safe on arbitrary nesting).
enum VisitTask<'a> {
    /// Check a slice of statements under `strict`.
    Stmts(&'a [Statement<'a>], ScriptStrictness),
    /// Check one statement under `strict`.
    Stmt(&'a Statement<'a>, ScriptStrictness),
    /// Check one declaration under `strict`.
    Decl(&'a Declaration<'a>, ScriptStrictness),
    /// Check one expression under `strict`.
    Expr(&'a Expression<'a>, ScriptStrictness),
    /// Check one class declaration or expression (always strict inside class body).
    Class(&'a Class<'a>),
    /// Check one function declaration or expression under enclosing `strict`.
    Function(&'a Function<'a>, ScriptStrictness),
}

/// Iterative pure-AST early-syntax checker state.
struct EarlySyntaxChecker<'a, 'out> {
    /// Source dialect (`SourceType::is_typescript`, `is_module`).
    source_type: SourceType,
    /// Active strictness context for the task currently being processed.
    strict: ScriptStrictness,
    /// Active iterative traversal worklist.
    stack: Vec<VisitTask<'a>>,
    /// Output diagnostic byte spans.
    out: &'out mut Vec<ByteSpan>,
}

/// Whether `directives` contains a `"use strict"` prologue directive.
#[inline]
fn has_use_strict(directives: &[oxc_ast::ast::Directive<'_>]) -> Flag {
    if directives
        .iter()
        .any(|dir| dir.directive.as_str() == "use strict")
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extract the name and metadata of one `ClassElement` matching Oxc's `ClassTableBuilder`.
fn classify_class_element<'a>(elem: &'a ClassElement<'a>) -> ClassifiedElement<'a> {
    match elem {
        ClassElement::PropertyDefinition(prop) => {
            prop.key.name().map_or(ClassifiedElement::Skip, |name| {
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: prop.key.span(),
                        is_static: if prop.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if prop.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind: MemberKind::Property,
                    },
                )
            })
        }
        ClassElement::AccessorProperty(prop) => {
            prop.key.name().map_or(ClassifiedElement::Skip, |name| {
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: prop.key.span(),
                        is_static: if prop.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if prop.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind: MemberKind::Accessor,
                    },
                )
            })
        }
        ClassElement::MethodDefinition(method) => {
            if method.kind.is_constructor() || method.value.is_typescript_syntax() {
                return ClassifiedElement::Skip;
            }
            method.key.name().map_or(ClassifiedElement::Skip, |name| {
                let kind = match method.kind {
                    MethodDefinitionKind::Method | MethodDefinitionKind::Constructor => {
                        MemberKind::Method
                    }
                    MethodDefinitionKind::Get => MemberKind::Getter,
                    MethodDefinitionKind::Set => MemberKind::Setter,
                };
                ClassifiedElement::Named(
                    name,
                    RecordedElement {
                        span: method.key.span(),
                        is_static: if method.r#static {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        is_private: if method.key.is_private_identifier() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        },
                        kind,
                    },
                )
            })
        }
        ClassElement::StaticBlock(_) | ClassElement::TSIndexSignature(_) => ClassifiedElement::Skip,
    }
}

/// Check `FormalParameters` for duplicate bound names in strict mode iteratively.
fn check_duplicate_params<'a>(params: &'a FormalParameters<'a>, out: &mut Vec<ByteSpan>) {
    if params.items.len() + usize::from(params.rest.is_some()) < 2 {
        return;
    }
    let mut seen: FxHashMap<&'a str, Span> = FxHashMap::default();
    let mut stack: Vec<&'a BindingPattern<'a>> = Vec::with_capacity(params.items.len() + 1);
    stack.extend(params.items.iter().rev().map(|item| &item.pattern));
    if let Some(rest) = &params.rest {
        stack.push(&rest.rest.argument);
    }
    while let Some(pat) = stack.pop() {
        match pat {
            BindingPattern::BindingIdentifier(ident) => {
                if let Some(prev) = seen.insert(ident.name.as_str(), ident.span) {
                    out.push(schemas::byte_span(prev));
                }
            }
            BindingPattern::AssignmentPattern(assign) => stack.push(&assign.left),
            BindingPattern::ObjectPattern(obj) => {
                if let Some(rest) = &obj.rest {
                    stack.push(&rest.argument);
                }
                stack.extend(obj.properties.iter().rev().map(|prop| &prop.value));
            }
            BindingPattern::ArrayPattern(arr) => {
                if let Some(rest) = &arr.rest {
                    stack.push(&rest.argument);
                }
                stack.extend(arr.elements.iter().rev().flatten());
            }
        }
    }
}

impl<'a> EarlySyntaxChecker<'a, '_> {
    /// Check `ClassBody` for duplicate private or TypeScript class elements matching Oxc semantics.
    fn check_class_body(&mut self, body: &ClassBody<'_>) {
        if body.body.len() < 2 {
            return;
        }
        let is_ts = self.source_type.is_typescript();
        let mut defined: FxHashMap<Cow<'_, str>, RecordedElement> =
            FxHashMap::with_capacity_and_hasher(body.body.len(), FxBuildHasher);
        for elem in &body.body {
            let ClassifiedElement::Named(name, cur) = classify_class_element(elem) else {
                continue;
            };
            if let Some(prev) = defined.insert(name, cur) {
                let pair_dup = cur.is_private == prev.is_private
                    && if cur.kind.is_getter_or_setter() == Flag::Raised
                        && prev.kind.is_getter_or_setter() == Flag::Raised
                    {
                        cur.kind == prev.kind || cur.is_static != prev.is_static
                    } else {
                        true
                    };
                let is_dup = if cur.is_private == Flag::Raised {
                    pair_dup
                } else if is_ts {
                    cur.is_static == prev.is_static && pair_dup
                } else {
                    false
                };
                if is_dup {
                    self.out.push(schemas::byte_span(prev.span));
                }
            }
        }
    }

    /// Push call/new argument expressions onto `self.stack` in reverse source order.
    fn push_arguments(&mut self, args: &'a [Argument<'a>]) {
        let strict = self.strict;
        self.stack.extend(
            args.iter()
                .rev()
                .filter_map(Argument::as_expression)
                .map(|arg_expr| VisitTask::Expr(arg_expr, strict)),
        );
    }

    /// Push child expressions of a `ChainElement` onto `self.stack`.
    fn push_chain_element(&mut self, chain: &'a ChainElement<'a>) {
        let strict = self.strict;
        match chain {
            ChainElement::CallExpression(call) => {
                self.push_arguments(&call.arguments);
                self.stack.push(VisitTask::Expr(&call.callee, strict));
            }
            ChainElement::ComputedMemberExpression(mem) => {
                self.stack.push(VisitTask::Expr(&mem.expression, strict));
                self.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::StaticMemberExpression(mem) => {
                self.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::PrivateFieldExpression(mem) => {
                self.stack.push(VisitTask::Expr(&mem.object, strict));
            }
            ChainElement::TSNonNullExpression(non_null) => {
                self.stack
                    .push(VisitTask::Expr(&non_null.expression, strict));
            }
        }
    }

    /// Push child expressions from an `ArrayExpression` or `ObjectExpression`.
    fn push_collection_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.strict;
        if let Expression::ArrayExpression(arr) = expr {
            for elem in arr.elements.iter().rev() {
                if let ArrayExpressionElement::SpreadElement(spread) = elem {
                    self.stack.push(VisitTask::Expr(&spread.argument, strict));
                } else if let Some(item) = elem.as_expression() {
                    self.stack.push(VisitTask::Expr(item, strict));
                } else {
                    // Array elision hole has no nested expression.
                }
            }
        } else if let Expression::ObjectExpression(obj) = expr {
            for prop in obj.properties.iter().rev() {
                match prop {
                    ObjectPropertyKind::ObjectProperty(item) => {
                        self.stack.push(VisitTask::Expr(&item.value, strict));
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        self.stack.push(VisitTask::Expr(&spread.argument, strict));
                    }
                }
            }
        } else {
            // Unreachable for callers passing only ArrayExpression or ObjectExpression.
        }
    }

    /// Push child expressions from member access or template expressions.
    fn push_member_or_template(&mut self, expr: &'a Expression<'a>) {
        let strict = self.strict;
        if let Expression::ComputedMemberExpression(mem) = expr {
            self.stack.push(VisitTask::Expr(&mem.expression, strict));
            self.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::StaticMemberExpression(mem) = expr {
            self.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::PrivateFieldExpression(mem) = expr {
            self.stack.push(VisitTask::Expr(&mem.object, strict));
        } else if let Expression::TemplateLiteral(tpl) = expr {
            self.stack.extend(
                tpl.expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
        } else if let Expression::TaggedTemplateExpression(tagged) = expr {
            self.stack.extend(
                tagged
                    .quasi
                    .expressions
                    .iter()
                    .rev()
                    .map(|item| VisitTask::Expr(item, strict)),
            );
            self.stack.push(VisitTask::Expr(&tagged.tag, strict));
        } else {
            // Unreachable for callers passing only member or template variants.
        }
    }

    /// Push child expressions/statements of `expr` that can contain classes, functions, or `with`.
    fn push_expr_children(&mut self, expr: &'a Expression<'a>) {
        let strict = self.strict;
        match expr {
            Expression::FunctionExpression(func) => {
                self.stack.push(VisitTask::Function(func, strict));
            }
            Expression::ClassExpression(class) => self.stack.push(VisitTask::Class(class)),
            Expression::ArrowFunctionExpression(arrow) => {
                let inner_strict = if strict == ScriptStrictness::Strict
                    || has_use_strict(&arrow.body.directives) == Flag::Raised
                {
                    ScriptStrictness::Strict
                } else {
                    ScriptStrictness::Sloppy
                };
                self.stack
                    .push(VisitTask::Stmts(&arrow.body.statements, inner_strict));
            }
            Expression::ParenthesizedExpression(paren) => {
                self.stack.push(VisitTask::Expr(&paren.expression, strict));
            }
            Expression::UnaryExpression(unary) => {
                self.stack.push(VisitTask::Expr(&unary.argument, strict));
            }
            Expression::AwaitExpression(await_expr) => {
                self.stack
                    .push(VisitTask::Expr(&await_expr.argument, strict));
            }
            Expression::YieldExpression(yield_expr) => {
                if let Some(arg) = &yield_expr.argument {
                    self.stack.push(VisitTask::Expr(arg, strict));
                }
            }
            Expression::BinaryExpression(bin) => {
                self.stack.push(VisitTask::Expr(&bin.right, strict));
                self.stack.push(VisitTask::Expr(&bin.left, strict));
            }
            Expression::LogicalExpression(log) => {
                self.stack.push(VisitTask::Expr(&log.right, strict));
                self.stack.push(VisitTask::Expr(&log.left, strict));
            }
            Expression::ConditionalExpression(cond) => {
                self.stack.push(VisitTask::Expr(&cond.alternate, strict));
                self.stack.push(VisitTask::Expr(&cond.consequent, strict));
                self.stack.push(VisitTask::Expr(&cond.test, strict));
            }
            Expression::AssignmentExpression(assign) => {
                self.stack.push(VisitTask::Expr(&assign.right, strict));
            }
            Expression::SequenceExpression(seq) => {
                self.stack.extend(
                    seq.expressions
                        .iter()
                        .rev()
                        .map(|item| VisitTask::Expr(item, strict)),
                );
            }
            Expression::CallExpression(call) => {
                self.push_arguments(&call.arguments);
                self.stack.push(VisitTask::Expr(&call.callee, strict));
            }
            Expression::NewExpression(call) => {
                self.push_arguments(&call.arguments);
                self.stack.push(VisitTask::Expr(&call.callee, strict));
            }
            Expression::ArrayExpression(_) | Expression::ObjectExpression(_) => {
                self.push_collection_expr(expr);
            }
            Expression::ChainExpression(chain) => self.push_chain_element(&chain.expression),
            Expression::ComputedMemberExpression(_)
            | Expression::StaticMemberExpression(_)
            | Expression::PrivateFieldExpression(_)
            | Expression::TemplateLiteral(_)
            | Expression::TaggedTemplateExpression(_) => self.push_member_or_template(expr),
            Expression::TSAsExpression(_)
            | Expression::TSSatisfiesExpression(_)
            | Expression::TSTypeAssertion(_)
            | Expression::TSNonNullExpression(_)
            | Expression::TSInstantiationExpression(_) => self.push_ts_wrapper_expr(expr),
            Expression::BooleanLiteral(_)
            | Expression::NullLiteral(_)
            | Expression::NumericLiteral(_)
            | Expression::BigIntLiteral(_)
            | Expression::RegExpLiteral(_)
            | Expression::StringLiteral(_)
            | Expression::Identifier(_)
            | Expression::Super(_)
            | Expression::ImportExpression(_)
            | Expression::ThisExpression(_)
            | Expression::UpdateExpression(_)
            | Expression::PrivateInExpression(_)
            | Expression::ImportMeta(_)
            | Expression::NewTarget(_)
            | Expression::JSXElement(_)
            | Expression::JSXFragment(_)
            | Expression::V8IntrinsicExpression(_) => {}
        }
    }

    /// Push the wrapped child expression of a TypeScript type-wrapper expression.
    fn push_ts_wrapper_expr(&mut self, expr: &'a Expression<'a>) {
        let strict = self.strict;
        let inner = if let Expression::TSAsExpression(cast) = expr {
            &cast.expression
        } else if let Expression::TSSatisfiesExpression(cast) = expr {
            &cast.expression
        } else if let Expression::TSTypeAssertion(cast) = expr {
            &cast.expression
        } else if let Expression::TSNonNullExpression(non_null) = expr {
            &non_null.expression
        } else if let Expression::TSInstantiationExpression(inst) = expr {
            &inst.expression
        } else {
            return;
        };
        self.stack.push(VisitTask::Expr(inner, strict));
    }

    /// Push child expressions from a `ForStatementInit`.
    fn push_for_init(&mut self, init: &'a ForStatementInit<'a>) {
        let strict = self.strict;
        if let ForStatementInit::VariableDeclaration(var_decl) = init {
            self.stack.extend(
                var_decl
                    .declarations
                    .iter()
                    .rev()
                    .filter_map(|decl| decl.init.as_ref())
                    .map(|init_expr| VisitTask::Expr(init_expr, strict)),
            );
        } else if let Some(init_expr) = init.as_expression() {
            self.stack.push(VisitTask::Expr(init_expr, strict));
        } else {
            // Other init forms carry no nested classes or functions.
        }
    }

    /// Push child items from an `ExportDefaultDeclarationKind`.
    fn push_export_default(&mut self, kind: &'a ExportDefaultDeclarationKind<'a>) {
        if let ExportDefaultDeclarationKind::FunctionDeclaration(func) = kind {
            self.stack
                .push(VisitTask::Function(func, ScriptStrictness::Strict));
        } else if let ExportDefaultDeclarationKind::ClassDeclaration(class) = kind {
            self.stack.push(VisitTask::Class(class));
        } else if let Some(expr) = kind.as_expression() {
            self.stack
                .push(VisitTask::Expr(expr, ScriptStrictness::Strict));
        } else {
            // Type-only default exports carry no executable statements or class bodies.
        }
    }

    /// Push child statements/expressions of a loop, `switch`, or `try` statement.
    fn push_control_stmt(&mut self, stmt: &'a Statement<'a>) {
        let strict = self.strict;
        if let Statement::WhileStatement(whl) = stmt {
            self.stack.push(VisitTask::Stmt(&whl.body, strict));
            self.stack.push(VisitTask::Expr(&whl.test, strict));
        } else if let Statement::DoWhileStatement(dowhl) = stmt {
            self.stack.push(VisitTask::Expr(&dowhl.test, strict));
            self.stack.push(VisitTask::Stmt(&dowhl.body, strict));
        } else if let Statement::ForStatement(for_stmt) = stmt {
            self.stack.push(VisitTask::Stmt(&for_stmt.body, strict));
            if let Some(init) = &for_stmt.init {
                self.push_for_init(init);
            }
        } else if let Statement::ForInStatement(for_in) = stmt {
            self.stack.push(VisitTask::Stmt(&for_in.body, strict));
            self.stack.push(VisitTask::Expr(&for_in.right, strict));
        } else if let Statement::ForOfStatement(for_of) = stmt {
            self.stack.push(VisitTask::Stmt(&for_of.body, strict));
            self.stack.push(VisitTask::Expr(&for_of.right, strict));
        } else if let Statement::SwitchStatement(sw) = stmt {
            self.stack.extend(
                sw.cases
                    .iter()
                    .rev()
                    .map(|case| VisitTask::Stmts(&case.consequent, strict)),
            );
            self.stack.push(VisitTask::Expr(&sw.discriminant, strict));
        } else if let Statement::TryStatement(try_stmt) = stmt {
            if let Some(fin) = &try_stmt.finalizer {
                self.stack.push(VisitTask::Stmts(&fin.body, strict));
            }
            if let Some(handler) = &try_stmt.handler {
                self.stack
                    .push(VisitTask::Stmts(&handler.body.body, strict));
            }
            self.stack
                .push(VisitTask::Stmts(&try_stmt.block.body, strict));
        } else {
            // Unreachable for callers passing only loop, switch, or try statements.
        }
    }

    /// Push child statements/expressions of `stmt` and record strict-mode `WithStatement` diagnostics.
    fn visit_stmt(&mut self, stmt: &'a Statement<'a>) {
        let strict = self.strict;
        match stmt {
            Statement::WithStatement(with_stmt) => {
                if strict == ScriptStrictness::Strict || self.source_type.is_typescript() {
                    self.out.push(ByteSpan {
                        start: Offset::from(with_stmt.span.start),
                        end: Offset::from(with_stmt.span.start.saturating_add(4)),
                    });
                }
                self.stack.push(VisitTask::Stmt(&with_stmt.body, strict));
                self.stack.push(VisitTask::Expr(&with_stmt.object, strict));
            }
            Statement::BlockStatement(block) => {
                self.stack.push(VisitTask::Stmts(&block.body, strict));
            }
            Statement::ExpressionStatement(expr_stmt) => {
                self.stack
                    .push(VisitTask::Expr(&expr_stmt.expression, strict));
            }
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    self.stack.push(VisitTask::Expr(arg, strict));
                }
            }
            Statement::ThrowStatement(thr) => {
                self.stack.push(VisitTask::Expr(&thr.argument, strict));
            }
            Statement::IfStatement(if_stmt) => {
                if let Some(alt) = &if_stmt.alternate {
                    self.stack.push(VisitTask::Stmt(alt, strict));
                }
                self.stack
                    .push(VisitTask::Stmt(&if_stmt.consequent, strict));
                self.stack.push(VisitTask::Expr(&if_stmt.test, strict));
            }
            Statement::WhileStatement(_)
            | Statement::DoWhileStatement(_)
            | Statement::ForStatement(_)
            | Statement::ForInStatement(_)
            | Statement::ForOfStatement(_)
            | Statement::SwitchStatement(_)
            | Statement::TryStatement(_) => self.push_control_stmt(stmt),
            Statement::LabeledStatement(labeled) => {
                self.stack.push(VisitTask::Stmt(&labeled.body, strict));
            }
            Statement::FunctionDeclaration(func) => {
                self.stack.push(VisitTask::Function(func, strict));
            }
            Statement::ClassDeclaration(class) => self.stack.push(VisitTask::Class(class)),
            Statement::VariableDeclaration(var_decl) => {
                self.stack.extend(
                    var_decl
                        .declarations
                        .iter()
                        .rev()
                        .filter_map(|decl| decl.init.as_ref())
                        .map(|init| VisitTask::Expr(init, strict)),
                );
            }
            Statement::ExportDefaultDeclaration(exp) => self.push_export_default(&exp.declaration),
            Statement::ExportNamedDeclaration(exp) => {
                if let Some(decl) = &exp.declaration {
                    self.stack
                        .push(VisitTask::Decl(decl, ScriptStrictness::Strict));
                }
            }
            Statement::TSModuleDeclaration(module_decl) => {
                if let Some(TSModuleDeclarationBody::TSModuleBlock(block)) = &module_decl.body {
                    self.stack.push(VisitTask::Stmts(&block.body, strict));
                }
            }
            Statement::BreakStatement(_)
            | Statement::ContinueStatement(_)
            | Statement::DebuggerStatement(_)
            | Statement::EmptyStatement(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::TSGlobalDeclaration(_)
            | Statement::TSImportEqualsDeclaration(_)
            | Statement::ImportDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::TSExportAssignment(_)
            | Statement::TSNamespaceExportDeclaration(_) => {}
        }
    }

    /// Push child items of a `Class` and check its body for duplicate class elements.
    fn visit_class(&mut self, class: &'a Class<'a>) {
        self.check_class_body(&class.body);
        for elem in class.body.body.iter().rev() {
            match elem {
                ClassElement::MethodDefinition(method) => {
                    self.stack
                        .push(VisitTask::Function(&method.value, ScriptStrictness::Strict));
                }
                ClassElement::PropertyDefinition(prop) => {
                    if let Some(val) = &prop.value {
                        self.stack
                            .push(VisitTask::Expr(val, ScriptStrictness::Strict));
                    }
                }
                ClassElement::AccessorProperty(prop) => {
                    if let Some(val) = &prop.value {
                        self.stack
                            .push(VisitTask::Expr(val, ScriptStrictness::Strict));
                    }
                }
                ClassElement::StaticBlock(block) => {
                    self.stack
                        .push(VisitTask::Stmts(&block.body, ScriptStrictness::Strict));
                }
                ClassElement::TSIndexSignature(_) => {}
            }
        }
        if let Some(super_class) = &class.super_class {
            self.stack
                .push(VisitTask::Expr(super_class, ScriptStrictness::Strict));
        }
    }

    /// Push child items of a `Declaration`.
    fn visit_decl(&mut self, decl: &'a Declaration<'a>) {
        let strict = self.strict;
        match decl {
            Declaration::FunctionDeclaration(func) => {
                self.stack.push(VisitTask::Function(func, strict));
            }
            Declaration::ClassDeclaration(class) => self.stack.push(VisitTask::Class(class)),
            Declaration::VariableDeclaration(var_decl) => {
                self.stack.extend(
                    var_decl
                        .declarations
                        .iter()
                        .rev()
                        .filter_map(|item| item.init.as_ref())
                        .map(|init| VisitTask::Expr(init, strict)),
                );
            }
            Declaration::TSModuleDeclaration(module_decl) => {
                if let Some(TSModuleDeclarationBody::TSModuleBlock(block)) = &module_decl.body {
                    self.stack.push(VisitTask::Stmts(&block.body, strict));
                }
            }
            Declaration::TSTypeAliasDeclaration(_)
            | Declaration::TSInterfaceDeclaration(_)
            | Declaration::TSEnumDeclaration(_)
            | Declaration::TSGlobalDeclaration(_)
            | Declaration::TSImportEqualsDeclaration(_) => {}
        }
    }
}

/// Collect pure-AST early syntax diagnostics into `out` without building `oxc_semantic`.
pub(in super::super) fn collect(program: &Program<'_>, out: &mut Vec<ByteSpan>) {
    out.clear();
    if program.body.is_empty() {
        return;
    }
    let root_strict =
        if program.source_type.is_module() || has_use_strict(&program.directives) == Flag::Raised {
            ScriptStrictness::Strict
        } else {
            ScriptStrictness::Sloppy
        };
    let mut checker = EarlySyntaxChecker {
        source_type: program.source_type,
        strict: root_strict,
        stack: Vec::with_capacity(32),
        out,
    };
    checker
        .stack
        .push(VisitTask::Stmts(&program.body, root_strict));
    while let Some(task) = checker.stack.pop() {
        match task {
            VisitTask::Stmts(stmts, strict) => {
                checker
                    .stack
                    .extend(stmts.iter().rev().map(|stmt| VisitTask::Stmt(stmt, strict)));
            }
            VisitTask::Stmt(stmt, strict) => {
                checker.strict = strict;
                checker.visit_stmt(stmt);
            }
            VisitTask::Decl(decl, strict) => {
                checker.strict = strict;
                checker.visit_decl(decl);
            }
            VisitTask::Expr(expr, strict) => {
                checker.strict = strict;
                checker.push_expr_children(expr);
            }
            VisitTask::Class(class) => checker.visit_class(class),
            VisitTask::Function(func, strict) => {
                let inner_strict = if strict == ScriptStrictness::Strict
                    || func
                        .body
                        .as_ref()
                        .is_some_and(|body| has_use_strict(&body.directives) == Flag::Raised)
                {
                    ScriptStrictness::Strict
                } else {
                    ScriptStrictness::Sloppy
                };
                if inner_strict == ScriptStrictness::Strict && !func.is_typescript_syntax() {
                    check_duplicate_params(&func.params, checker.out);
                }
                if let Some(body) = &func.body {
                    checker
                        .stack
                        .push(VisitTask::Stmts(&body.statements, inner_strict));
                }
            }
        }
    }
}
