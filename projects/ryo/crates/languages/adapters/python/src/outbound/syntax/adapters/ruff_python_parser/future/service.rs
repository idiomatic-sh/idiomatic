//! Compiler directives: `from __future__` imports are valid only in a module prefix, and only known features enable a mode.

use super::super::constants::{
    ANNOTATIONS, FUTURE, FUTURE_FEATURES, FUTURE_IMPORT_NOT_FIRST_MESSAGE,
    LAZY_FUTURE_IMPORT_MESSAGE,
};
use super::super::types::{
    DiagnosticMessage, FutureAnnotations, FutureValidity, SemanticSyntaxDiagnostic,
};
use ruff_python_ast::Stmt;
use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::{DiagnosticCode, DiagnosticPhase, TreeImpact};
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
        walk_stmt(self, stmt);
    }
}

/// Validate compiler directives and enable features only in a legal module prefix.
/// Relative imports are ordinary imports, and rejected directives never enable a mode.
fn module_future_annotations(
    module: &ruff_python_ast::ModModule,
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

/// Checks module directives before walking any annotations.
pub(in super::super) trait FutureImportsCheck {
    /// Checks module directives before walking any annotations.
    fn directives(
        &self,
        module: &ruff_python_ast::ModModule,
    ) -> super::super::types::FutureDirectives;
}

/// Configured future pass of the native Python parser.
pub(in super::super) struct FutureImportsService<I> {
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments> FutureImportsService<I> {
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> FutureImportsCheck for FutureImportsService<I> {
    fn directives(
        &self,
        module: &ruff_python_ast::ModModule,
    ) -> super::super::types::FutureDirectives {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.directives)
            )));
        let mut errors = Vec::new();
        let annotations = module_future_annotations(module, &mut errors);
        let answer = super::super::types::FutureDirectives {
            annotations,
            errors,
        };
        self.instruments.leave(mark, &[]);
        answer
    }
}
