//! Read one root or fragment statement.
use crate::program_line::types::FragmentLine;
use crate::program_line::types::ProgramLine;

/// Read one root or fragment statement.
pub trait ProgramLineServicePort<Cursor, Fault>: Send + Sync {
    /// One line of a program: a parameter declaration, a `let` step or an `emit`.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid line.
    fn line(&self, input: &mut Cursor) -> Result<ProgramLine, Fault>;
    /// Parses one import, signature, declaration, step, or return line in a module.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid fragment line.
    fn fragment_line(&self, input: &mut Cursor) -> Result<FragmentLine, Fault>;
}
