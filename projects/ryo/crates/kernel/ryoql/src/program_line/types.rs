//! Written statements before assembly.

use crate::program::types::{
    FragmentInput, FragmentReturn, ImportDeclaration, LetStep, ParameterDeclaration,
    RelationSignature, WrittenEmit, WrittenObservation,
};
use crate::query_tokens::types::QuerySpan;
/// One line of a program, before the lines are put together.
pub(crate) enum ProgramLine {
    /// An import declaration.
    Import(ImportDeclaration),
    /// A `param` line: a parameter the program is given.
    Parameter(ParameterDeclaration),
    /// A `let` line: a step that makes rows.
    Step(LetStep),
    /// A separately named semantic output.
    Observe(WrittenObservation),
    /// The `emit` line: the step whose rows are the findings.
    Emit(WrittenEmit),
}

/// One fragment module line before the module document is assembled.
pub(crate) enum FragmentLine {
    /// A module dependency declaration.
    Import(ImportDeclaration),
    /// A declared relation input.
    Input(FragmentInput),
    /// A scalar parameter declaration.
    Parameter(ParameterDeclaration),
    /// The module output signature and its source span.
    Output {
        /// The declared columns.
        signature: RelationSignature,
        /// Where the declaration is written.
        span: QuerySpan,
    },
    /// A module-local step definition.
    Step(LetStep),
    /// The returned module step.
    Return(FragmentReturn),
}
