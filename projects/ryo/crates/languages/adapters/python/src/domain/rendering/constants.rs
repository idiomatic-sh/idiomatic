//! The constants of the `rendering` concept.

/// What joins the rendered items of a tuple or a list.
pub(crate) const LIST_SEPARATOR: &str = ", ";

/// Render context name for an assignment target.
pub(crate) const ASSIGNMENT_TARGET: &str = "assignment-target";
/// Render context name for an attribute receiver.
pub(crate) const ATTRIBUTE_RECEIVER: &str = "attribute-receiver";
/// Render context name for a positional call argument.
pub(crate) const POSITIONAL_ARGUMENT: &str = "positional-argument";
