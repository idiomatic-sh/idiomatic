//! Compiler directives: `from __future__` imports are valid only in a module prefix, and only known features enable a mode.
use super::super::constants::{
    ANNOTATIONS, BRACES, FUTURE, FUTURE_FEATURE_NOT_DEFINED, FUTURE_FEATURES,
    FUTURE_IMPORT_NOT_FIRST_MESSAGE, LAZY_FUTURE_IMPORT_MESSAGE, NOT_A_CHANCE, NOT_DEFINED,
    UNKNOWN_FEATURE,
};
use super::super::types::{
    DiagnosticMessage, FutureAnnotations, FutureDirectives, FutureValidity, ParserRefusal, Said,
    SemanticSyntaxDiagnostic,
};
use super::{RuffPasses, RuffReader};
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::AnnotatedDeclarations;
use ruff_python_ast::token::{TokenKind, Tokens};
use ruff_python_ast::{ExceptHandler, ModModule, Stmt, StmtImportFrom, StmtTry};
use ruff_text_size::{Ranged, TextRange};
use ryo_language::DiagnosticCode;
use ryo_language::DiagnosticMetadata;
use ryo_language::DiagnosticPhase;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::TreeImpact;
use std::collections::HashSet;

/// Accumulated state while checking `from __future__ import ...` statements in a module.
struct FutureCheckState<'a> {
    /// Byte ranges where future imports are syntactically permitted.
    permitted: &'a HashSet<TextRange>,
    /// Whether `from __future__ import annotations` was seen.
    enabled: FutureAnnotations,
    /// Whether all future imports seen so far are valid.
    valid: FutureValidity,
    /// Accumulated semantic diagnostics for invalid future imports.
    errors: &'a mut Vec<SemanticSyntaxDiagnostic>,
}

/// Records one invalid future-import diagnostic and marks future imports invalid.
fn report_future(
    state: &mut FutureCheckState<'_>,
    code: DiagnosticCode,
    range: TextRange,
    message: DiagnosticMessage,
) {
    state.valid = FutureValidity(false);
    state.errors.push(SemanticSyntaxDiagnostic {
        message,
        range,
        // Future-statement validity is checked after a complete AST is parsed.
        // Preserve the complete AST; the edge chooses its diagnostic namespace by cause.
        code,
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
    });
}

/// Checks every statement in `stmts` (including nested compound blocks) for `from __future__` directives.
fn visit_future_stmts(stmts: &[Stmt], state: &mut FutureCheckState<'_>) {
    for stmt in stmts {
        match stmt {
            Stmt::ImportFrom(import) => {
                if import.level == 0 && import.module.as_deref() == Some(FUTURE) {
                    let valid_position = state.permitted.contains(&import.range());
                    if !valid_position {
                        report_future(
                            state,
                            super::super::constants::FUTURE_DIRECTIVE_INVALID,
                            import.range(),
                            FUTURE_IMPORT_NOT_FIRST_MESSAGE.into(),
                        );
                    }
                    if import.is_lazy {
                        report_future(
                            state,
                            super::super::constants::FUTURE_LAZY_INVALID,
                            import.range(),
                            LAZY_FUTURE_IMPORT_MESSAGE.into(),
                        );
                    }
                    let known = import
                        .names
                        .iter()
                        .all(|alias| FUTURE_FEATURES.contains(&alias.name.as_str()));
                    state.valid.0 &= known;
                    state.enabled.0 |= valid_position
                        && !import.is_lazy
                        && known
                        && import
                            .names
                            .iter()
                            .any(|alias| alias.name.as_str() == ANNOTATIONS);
                }
            }
            Stmt::FunctionDef(function) => visit_future_stmts(&function.body, state),
            Stmt::ClassDef(class) => visit_future_stmts(&class.body, state),
            Stmt::For(for_stmt) => {
                visit_future_stmts(&for_stmt.body, state);
                visit_future_stmts(&for_stmt.orelse, state);
            }
            Stmt::While(while_stmt) => {
                visit_future_stmts(&while_stmt.body, state);
                visit_future_stmts(&while_stmt.orelse, state);
            }
            Stmt::If(if_stmt) => {
                visit_future_stmts(&if_stmt.body, state);
                for clause in &if_stmt.elif_else_clauses {
                    visit_future_stmts(&clause.body, state);
                }
            }
            Stmt::With(with_stmt) => visit_future_stmts(&with_stmt.body, state),
            Stmt::Match(match_stmt) => {
                for case in &match_stmt.cases {
                    visit_future_stmts(&case.body, state);
                }
            }
            Stmt::Try(try_stmt) => {
                visit_future_stmts(&try_stmt.body, state);
                for handler in &try_stmt.handlers {
                    let ExceptHandler::ExceptHandler(handler) = handler;
                    visit_future_stmts(&handler.body, state);
                }
                visit_future_stmts(&try_stmt.orelse, state);
                visit_future_stmts(&try_stmt.finalbody, state);
            }
            Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::TypeAlias(_)
            | Stmt::Assign(_)
            | Stmt::AugAssign(_)
            | Stmt::AnnAssign(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Import(_)
            | Stmt::Global(_)
            | Stmt::Nonlocal(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => {}
        }
    }
}

/// Whether a module's annotations are postponed: under a valid future import, or in a stub, which is never run.
pub(in super::super) fn annotations_deferred(
    future: FutureAnnotations,
    kind: PythonSourceKind,
) -> Flag {
    if future.0 || kind == PythonSourceKind::Stub {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// What a declaration `x: T` without a value does to `x` in a source of this kind: a stub, which is never run, declares `x` by
/// the typing specification; a module that runs gives it no value.
pub(in super::super) const fn annotated_declarations(
    kind: PythonSourceKind,
) -> AnnotatedDeclarations {
    match kind {
        PythonSourceKind::Stub => AnnotatedDeclarations::Declared,
        PythonSourceKind::Python => AnnotatedDeclarations::Unbound,
    }
}

/// The text of the module property that records [`annotated_declarations`].
pub(in super::super) fn declarations_text(
    declarations: AnnotatedDeclarations,
) -> NameText<'static> {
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
pub(in super::super) fn annotation_timing(deferred: Flag) -> NameText<'static> {
    NameText::from(if deferred == Flag::Raised {
        crate::domain::syntax::constants::MODULE_ANNOTATIONS_DEFERRED
    } else {
        crate::domain::syntax::constants::MODULE_ANNOTATIONS_IMMEDIATE
    })
}

/// Validate compiler directives and enable features only in a legal module prefix.
/// Relative imports are ordinary imports, and rejected directives never enable a mode.
pub(in super::super) fn module_future_annotations(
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
    let mut state = FutureCheckState {
        permitted: &permitted,
        enabled: FutureAnnotations(false),
        valid: FutureValidity(true),
        errors,
    };
    visit_future_stmts(&module.body, &mut state);
    FutureAnnotations(state.enabled.0 && state.valid.0)
}

/// Where `CPython`'s parser refuses a `try` the library reads without an error: an `else` with no `except` before it (`CPython`: "expected
/// 'except' or 'finally' block", at the `else`). The library refuses a `try` with neither `except` nor `finally`, and nothing else
/// of this.
#[must_use = "returns a value that should be used by the caller"]
pub(in super::super) fn else_without_except(
    statement: &StmtTry,
    tokens: &Tokens,
) -> Option<TextRange> {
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
pub(in super::super) fn unknown_futures(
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
pub(in super::super) trait FutureImportsCheckServicePort {
    /// Checks module directives before walking any annotations.
    fn directives(&self, module: &ModModule) -> FutureDirectives;
}

impl<I: Instruments, N, G, T, H> FutureImportsCheckServicePort
    for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn directives(&self, module: &ModModule) -> FutureDirectives {
        let mark = self.config.instruments.enter(PointName::from(concat!(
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
        self.config.instruments.leave(mark, &[]);
        answer
    }
}
