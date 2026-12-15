//! Compiler directives: `from __future__` imports are valid only in a module prefix, and only known features enable a mode.
use super::super::constants::{
    ANNOTATIONS, BRACES, FUTURE, FUTURE_FEATURE_NOT_DEFINED, FUTURE_FEATURES,
    FUTURE_IMPORT_NOT_FIRST_MESSAGE, LAZY_FUTURE_IMPORT_MESSAGE, NOT_A_CHANCE, NOT_DEFINED,
    UNKNOWN_FEATURE,
};
use super::super::types::{
    DiagnosticMessage, FutureAnnotations, FutureDirectives, FutureValidity, ParserRefusal,
    RuffPasses, Said, SemanticSyntaxDiagnostic,
};
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::AnnotatedDeclarations;
use ruff_python_ast::token::{TokenKind, Tokens};
use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::{ModModule, Stmt, StmtImportFrom, StmtTry, visitor};
use ruff_text_size::{Ranged, TextRange};
use ryo_language::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, Flag, Instruments, NameText, PointName,
    TreeImpact,
};
use std::collections::HashSet;

/// Visitor checking placement and feature names of `from __future__ import ...` statements.
struct FutureImports<'a> {
    /// Byte ranges where future imports are syntactically permitted.
    permitted: &'a HashSet<TextRange>,
    /// Whether `from __future__ import annotations` was seen.
    enabled: FutureAnnotations,
    /// Whether all future imports seen so far are valid.
    valid: FutureValidity,
    /// Accumulated semantic diagnostics for invalid future imports.
    errors: &'a mut Vec<SemanticSyntaxDiagnostic>,
}

impl FutureImports<'_> {
    /// Records one invalid future-import diagnostic and marks future imports invalid.
    fn report(&mut self, code: DiagnosticCode, range: TextRange, message: DiagnosticMessage) {
        self.valid = FutureValidity(false);
        self.errors.push(SemanticSyntaxDiagnostic {
            message,
            range,
            // Future-statement validity is checked after a complete AST is parsed.
            // Preserve the complete AST; the edge chooses its diagnostic namespace by cause.
            code,
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::Preserved,
        });
    }
}

impl<'a> Visitor<'a> for FutureImports<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::ImportFrom(import) = stmt
            && import.level == 0
            && import.module.as_deref() == Some(FUTURE)
        {
            let valid_position = self.permitted.contains(&import.range());
            if !valid_position {
                self.report(
                    super::super::constants::FUTURE_DIRECTIVE_INVALID,
                    import.range(),
                    FUTURE_IMPORT_NOT_FIRST_MESSAGE.into(),
                );
            }
            if import.is_lazy {
                self.report(
                    super::super::constants::FUTURE_LAZY_INVALID,
                    import.range(),
                    LAZY_FUTURE_IMPORT_MESSAGE.into(),
                );
            }
            let known = import
                .names
                .iter()
                .all(|alias| FUTURE_FEATURES.contains(&alias.name.as_str()));
            self.valid.0 &= known;
            self.enabled.0 |= valid_position
                && !import.is_lazy
                && known
                && import
                    .names
                    .iter()
                    .any(|alias| alias.name.as_str() == ANNOTATIONS);
        }
        visitor::walk_stmt(self, stmt);
    }
}

/// Whether a module's annotations are postponed: under a valid future import, or in a stub, which is never run.
pub(crate) fn annotations_deferred(future: FutureAnnotations, kind: PythonSourceKind) -> Flag {
    if future.0 || kind == PythonSourceKind::Stub {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// What a declaration `x: T` without a value does to `x` in a source of this kind: a stub, which is never run, declares `x` by
/// the typing specification; a module that runs gives it no value.
pub(crate) const fn annotated_declarations(kind: PythonSourceKind) -> AnnotatedDeclarations {
    match kind {
        PythonSourceKind::Stub => AnnotatedDeclarations::Declared,
        PythonSourceKind::Python => AnnotatedDeclarations::Unbound,
    }
}

/// The text of the module property that records [`annotated_declarations`].
pub(crate) fn declarations_text(declarations: AnnotatedDeclarations) -> NameText<'static> {
    NameText::from(match declarations {
        AnnotatedDeclarations::Declared => {
            crate::domain::syntax::constants::MODULE_DECLARATIONS_DECLARED
        }
        AnnotatedDeclarations::Unbound => {
            crate::domain::syntax::constants::MODULE_DECLARATIONS_UNBOUND
        }
    })
}

/// The text of the module property that records [`annotations_deferred`].
pub(crate) fn annotation_timing(deferred: Flag) -> NameText<'static> {
    NameText::from(if deferred == Flag::Raised {
        crate::domain::syntax::constants::MODULE_ANNOTATIONS_DEFERRED
    } else {
        crate::domain::syntax::constants::MODULE_ANNOTATIONS_IMMEDIATE
    })
}

/// Validate compiler directives and enable features only in a legal module prefix.
/// Relative imports are ordinary imports, and rejected directives never enable a mode.
pub(crate) fn module_future_annotations(
    module: &ModModule,
    errors: &mut Vec<SemanticSyntaxDiagnostic>,
) -> FutureAnnotations {
    let mut permitted = HashSet::new();
    for (index, statement) in module.body.iter().enumerate() {
        if index == 0
            && matches!(statement, Stmt::Expr(expression) if expression.value.is_string_literal_expr())
        {
            continue;
        }
        if let Stmt::ImportFrom(import) = statement
            && import.level == 0
            && import.module.as_deref() == Some(FUTURE)
        {
            let _was_new = permitted.insert(import.range());
        } else {
            break;
        }
    }
    let mut visitor = FutureImports {
        permitted: &permitted,
        enabled: FutureAnnotations(false),
        valid: FutureValidity(true),
        errors,
    };
    for statement in &module.body {
        visitor.visit_stmt(statement);
    }
    FutureAnnotations(visitor.enabled.0 && visitor.valid.0)
}

/// Where `CPython`'s parser refuses a `try` the library reads without an error: an `else` with no `except` before it (`CPython`: "expected
/// 'except' or 'finally' block", at the `else`). The library refuses a `try` with neither `except` nor `finally`, and nothing else
/// of this.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn else_without_except(statement: &StmtTry, tokens: &Tokens) -> Option<TextRange> {
    if !statement.handlers.is_empty() {
        return None;
    }
    let from = statement.body.last().map_or(statement.start(), Ranged::end);
    let to = statement.orelse.first()?.start();
    tokens
        .in_range(TextRange::new(from, to))
        .iter()
        .find(|token| token.kind() == TokenKind::Else)
        .map(Ranged::range)
}

/// Where `CPython`'s parser refuses a feature of `from __future__ import ...` it does not know, and what it says: each alias whose
/// name is none of `__future__`'s features. The library reads any name there without an error.
pub(crate) fn unknown_futures(
    statement: &StmtImportFrom,
) -> impl Iterator<Item = ParserRefusal> + '_ {
    let future = statement.level == 0
        && statement
            .module
            .as_ref()
            .is_some_and(|module| module.as_str() == FUTURE);
    statement
        .names
        .iter()
        .filter(move |alias| future && !FUTURE_FEATURES.contains(&alias.name.as_str()))
        .map(|alias| {
            let said = if alias.name.as_str() == BRACES {
                NOT_A_CHANCE.to_owned()
            } else {
                format!("{UNKNOWN_FEATURE}{}{NOT_DEFINED}", alias.name.as_str())
            };
            ParserRefusal {
                at: alias.name.range(),
                said: Said(said),
                metadata: DiagnosticMetadata {
                    phase: DiagnosticPhase::Validation,
                    impact: TreeImpact::Preserved,
                    code: FUTURE_FEATURE_NOT_DEFINED,
                },
            }
        })
}

/// Checks module directives before walking any annotations.
pub(in super::super) trait FutureImportsCheck {
    /// Checks module directives before walking any annotations.
    fn directives(&self, module: &ModModule) -> FutureDirectives;
}

impl<I: Instruments, N, G> FutureImportsCheck for RuffPasses<I, N, G> {
    fn directives(&self, module: &ModModule) -> FutureDirectives {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.directives)
        )));
        let mut errors = Vec::new();
        let annotations = module_future_annotations(module, &mut errors);
        let answer = FutureDirectives {
            annotations,
            errors,
        };
        self.instruments.leave(mark, &[]);
        answer
    }
}
