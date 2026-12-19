//! Written statements before assembly.
use crate::program::types::FragmentInput;
use crate::program::types::FragmentReturn;
use crate::program::types::ImportDeclaration;
use crate::program::types::LetStep;
use crate::program::types::ParameterDeclaration;
use crate::program::types::RelationSignature;
use crate::program::types::WrittenEmit;
use crate::program::types::WrittenObservation;
use crate::query_tokens::types::QuerySpan;

/// One line of a program, before the lines are put together.
#[derive(Debug)]
pub enum ProgramLine {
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
#[derive(Debug)]
pub enum FragmentLine {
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
