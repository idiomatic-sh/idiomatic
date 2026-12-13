//! Read one root or fragment statement.
use super::types::{FragmentLine, ProgramLine};
use crate::program::types::{
    FragmentInput, FragmentReturn, ImportDeclaration, LetStep, ParameterDeclaration,
    RelationSignature, WrittenEmit, WrittenObservation,
};

/// Read one root or fragment statement.
pub(crate) trait ProgramLines<Cursor, Fault>: Send + Sync {
    /// One line of a program: a parameter declaration, a `let` step or an `emit`.
    fn line(&self, input: &mut Cursor) -> Result<ProgramLine, Fault>;
    /// Parses one import, signature, declaration, step, or return line in a module.
    fn fragment_line(&self, input: &mut Cursor) -> Result<FragmentLine, Fault>;
}
/// Supporting productions of this grammar.
pub(crate) trait DeclarationGrammar<Cursor, Fault>: ProgramLines<Cursor, Fault> {
    /// `input candidates: relation<id: node, file: file, span: span>;`.
    fn fragment_input_line(&self, input: &mut Cursor) -> Result<FragmentInput, Fault>;
    /// `output relation<id: node, file: file, span: span>;`.
    fn fragment_output_line(&self, input: &mut Cursor) -> Result<FragmentLine, Fault>;
    /// Parses an ordered relation signature with byte spans for each declared column.
    fn relation_signature(&self, input: &mut Cursor) -> Result<RelationSignature, Fault>;
    /// `return step;`.
    fn fragment_return_line(&self, input: &mut Cursor) -> Result<FragmentReturn, Fault>;
    /// `observe matched as "usage";`: a semantic output that never becomes a diagnostic by itself.
    fn observe_line(&self, input: &mut Cursor) -> Result<WrittenObservation, Fault>;
    /// `import suppress from "shared/suppress";`.
    fn import_line(&self, input: &mut Cursor) -> Result<ImportDeclaration, Fault>;
    /// `param max-lines: integer;`.
    fn parameter_line(&self, input: &mut Cursor) -> Result<ParameterDeclaration, Fault>;
    /// `emit step subject column key(columns);`.
    fn emit_line(&self, input: &mut Cursor) -> Result<WrittenEmit, Fault>;
    /// `let name = expression;`.
    fn step_line(&self, input: &mut Cursor) -> Result<LetStep, Fault>;
}
