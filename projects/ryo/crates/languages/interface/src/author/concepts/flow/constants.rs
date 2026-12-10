//! Closed vocabulary spellings for control-flow edge and step kinds.

/// Edge kind for fall-through or a branch's false arm.
pub(super) const NORMAL: &str = "normal";
/// Edge kind for a branch's true arm or labeled jump.
pub(super) const JUMP: &str = "jump";
/// Edge kind from the end of a loop back to its header.
pub(super) const BACKEDGE: &str = "backedge";
/// Edge kind into a cleanup join block.
pub(super) const JOIN: &str = "join";
/// Edge kind entering a cleanup block.
pub(super) const FINALIZE: &str = "finalize";
/// Edge kind entering a nested function's first block.
pub(super) const NEW_FUNCTION: &str = "new-function";
/// Edge kind entering the unreachable block after an abrupt exit.
pub(super) const UNREACHABLE: &str = "unreachable";
/// Edge kind entering an explicit error handler.
pub(super) const ERROR_EXPLICIT: &str = "error-explicit";
/// Edge kind exiting a function on an uncaught error.
pub(super) const ERROR_IMPLICIT: &str = "error-implicit";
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
