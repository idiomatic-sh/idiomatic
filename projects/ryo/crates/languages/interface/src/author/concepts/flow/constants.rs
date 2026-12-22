//! Closed vocabulary spellings for control-flow edge and step kinds.

/// Normal completion.
pub(super) const CONTROL: &str = "control";
/// Exceptional transfer.
pub(super) const EXCEPTION: &str = "exception";
/// Step kind for an ordinary statement.
pub(super) const STATEMENT: &str = "statement";
/// Step kind for a return with a value.
pub(super) const RETURN: &str = "return";
/// Step kind for a return without a value.
pub(super) const RETURN_UNDEFINED: &str = "return-undefined";
/// Step kind for an unlabeled break.
pub(super) const BREAK: &str = "break";
/// Step kind for a labeled break.
pub(super) const BREAK_LABELED: &str = "break-labeled";
/// Step kind for an unlabeled continue.
pub(super) const CONTINUE: &str = "continue";
/// Step kind for a labeled continue.
pub(super) const CONTINUE_LABELED: &str = "continue-labeled";
/// Step kind for raising an error.
pub(super) const THROW: &str = "throw";
/// Step kind for a branching condition.
pub(super) const CONDITION: &str = "condition";
/// Step kind for iterating over values.
pub(super) const ITERATION_OF: &str = "iteration-of";
/// Step kind for iterating over keys or properties.
pub(super) const ITERATION_IN: &str = "iteration-in";
