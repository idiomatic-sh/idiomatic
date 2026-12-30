//! Shared worklist state and push helpers for the iterative pure-AST early-syntax passes.

use super::super::constants::USE_STRICT_DIRECTIVE;
use super::early_syntax_nodes::PresentNodes;
use super::early_syntax_redecl::{RedeclTracker, ScriptStrictness};
use crate::domain::nodes::types::Node;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentTarget, BindingPattern, CatchClause, Class, Declaration,
    Decorator, Directive, Expression, Function, JSXElement, JSXFragment, Statement, SwitchCase,
    TSEnumDeclaration, TSEnumMemberName, TSModuleDeclaration, TSModuleDeclarationName,
    VariableDeclaration,
};
use oxc_span::SourceType;
use ryo_language::Flag;

/// Explicit stack frame for iterative early-syntax traversal (stack-safe on arbitrary nesting).
#[derive(Clone, Copy)]
pub(super) enum VisitTask<'a> {
    /// Pop the innermost lexical/var scope frame from `RedeclTracker`.
    PopScope,
    /// Check a slice of statements inside the current scope under `strict`.
    Stmts(&'a [Statement<'a>], ScriptStrictness),
    /// Enter a `Block` scope, check its statements under `strict`, then pop.
    Block(&'a [Statement<'a>], ScriptStrictness),
    /// Enter a `StaticBlock` scope, check its statements in strict mode, then pop.
    StaticBlock(&'a [Statement<'a>]),
    /// Enter a `Switch` block scope, check all cases under `strict`, then pop.
    SwitchCases(&'a [SwitchCase<'a>], ScriptStrictness),
    /// Enter a `Catch` scope, bind parameter, check catch body under `strict`, then pop.
    Catch(&'a CatchClause<'a>, ScriptStrictness),
    /// Enter a `TsModule` scope for a TypeScript `namespace` / `module` body, then pop.
    TsModule(&'a TSModuleDeclaration<'a>, ScriptStrictness),
    /// Check one statement under `strict`.
    Stmt(&'a Statement<'a>, ScriptStrictness),
    /// Check one declaration under `strict`.
    Decl(&'a Declaration<'a>, ScriptStrictness),
    /// Check one expression under `strict`.
    Expr(&'a Expression<'a>, ScriptStrictness),
    /// Check default expressions and computed keys inside one `BindingPattern` under `strict`.
    BindingPat(&'a BindingPattern<'a>, ScriptStrictness),
    /// Check default expressions and computed keys inside one `AssignmentTarget` under `strict`.
    AssignTarget(&'a AssignmentTarget<'a>, ScriptStrictness),
    /// Check one class declaration or expression (always strict inside class body).
    Class(&'a Class<'a>),
    /// Check one function declaration or expression under enclosing `strict`.
    Function(&'a Function<'a>, ScriptStrictness),
    /// Check one arrow function expression under enclosing `strict`.
    Arrow(&'a ArrowFunctionExpression<'a>, ScriptStrictness),
    /// Check one JSX element's attribute expressions and children under `strict`.
    JsxElement(&'a JSXElement<'a>, ScriptStrictness),
    /// Check one JSX fragment's children under `strict`.
    JsxFragment(&'a JSXFragment<'a>, ScriptStrictness),
}

/// Iterative pure-AST early-syntax checker state.
pub(super) struct EarlySyntaxChecker<'a, 'out> {
    /// Source dialect (`SourceType::is_typescript`, `is_module`).
    pub(super) source_type: SourceType,
    /// Active strictness context for the task currently being processed.
    pub(super) strict: ScriptStrictness,
    /// Flat-stack lexical/binding redeclaration tracker (also owns the diagnostic output buffer).
    pub(super) redecl: RedeclTracker<'a, 'out>,
    /// Active iterative traversal worklist.
    pub(super) stack: Vec<VisitTask<'a>>,
    /// Present `ESTree` node kinds accumulated during early-syntax traversal.
    pub(super) present: PresentNodes<'a>,
}

/// Whether `directives` contains a `"use strict"` prologue directive.
#[inline]
pub(super) fn has_use_strict(directives: &[Directive<'_>]) -> Flag {
    if directives
        .iter()
        .any(|dir| dir.directive.as_str() == USE_STRICT_DIRECTIVE)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<'a> EarlySyntaxChecker<'a, '_> {
    /// Push declarator binding-pattern expressions and initializers for `var_decl`.
    pub(super) fn push_var_decl_exprs(&mut self, var_decl: &'a VariableDeclaration<'a>) {
        let strict = self.strict;
        self.present.mark(Node::VariableDeclaration);
        for decl in var_decl.declarations.iter().rev() {
            self.present.mark(Node::VariableDeclarator);
            if let Some(item) = decl.type_annotation.as_deref() {
                self.present.mark_subtree(AstKind::TSTypeAnnotation(item));
            }
            if let Some(init) = &decl.init {
                self.stack.push(VisitTask::Expr(init, strict));
            }
            self.stack.push(VisitTask::BindingPat(&decl.id, strict));
        }
    }

    /// Mark the header kinds (`TSModuleDeclaration` + id) of a `TSModuleDeclaration`.
    #[inline]
    pub(super) fn mark_ts_module_header(&mut self, module_decl: &TSModuleDeclaration<'_>) {
        self.present.mark(Node::TSModuleDeclaration);
        match &module_decl.id {
            TSModuleDeclarationName::Identifier(_) => self.present.mark(Node::Identifier),
            TSModuleDeclarationName::StringLiteral(_) => self.present.mark(Node::Literal),
        }
    }

    /// Push executable member expressions of a `TSEnumDeclaration` onto `self.stack` in reverse source order.
    pub(super) fn push_ts_enum_exprs(
        &mut self,
        en: &'a TSEnumDeclaration<'a>,
        strict: ScriptStrictness,
    ) {
        for member in en.body.members.iter().rev() {
            if let Some(init) = &member.initializer {
                self.stack.push(VisitTask::Expr(init, strict));
            }
            if let TSEnumMemberName::ComputedTemplateString(tpl) = &member.id {
                self.stack.extend(
                    tpl.expressions
                        .iter()
                        .rev()
                        .map(|expr| VisitTask::Expr(expr, strict)),
                );
            }
        }
    }

    /// Push decorator expressions onto `self.stack` in reverse source order.
    pub(super) fn push_decorators(
        &mut self,
        decorators: &'a [Decorator<'a>],
        strict: ScriptStrictness,
    ) {
        self.stack.extend(
            decorators
                .iter()
                .rev()
                .map(|dec| VisitTask::Expr(&dec.expression, strict)),
        );
    }
}
