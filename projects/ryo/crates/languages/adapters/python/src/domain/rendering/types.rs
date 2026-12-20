//! Python-owned syntax rendering roles and context decoding.

use ryo_language::RenderContext;

/// Rendered Python expression text produced by `RenderingServicePort::render`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RenderedText(pub String);

/// Syntax role in which Python renders an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenderRole {
    /// Target of an assignment statement.
    AssignmentTarget,
    /// Receiver expression of an attribute access.
    AttributeReceiver,
    /// Positional argument in a call or subscript.
    PositionalArgument,
}

/// Result of parsing a query-supplied `RenderContext` string into Python's `RenderRole`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenderRead {
    /// Recognized Python rendering role.
    Role(RenderRole),
    /// Context spelling not owned by Python's renderer.
    Other,
}

impl From<&RenderContext> for RenderRead {
    fn from(context: &RenderContext) -> Self {
        match context.as_ref() {
            super::constants::ASSIGNMENT_TARGET => Self::Role(RenderRole::AssignmentTarget),
            super::constants::ATTRIBUTE_RECEIVER => Self::Role(RenderRole::AttributeReceiver),
            super::constants::POSITIONAL_ARGUMENT => Self::Role(RenderRole::PositionalArgument),
            _ => Self::Other,
        }
    }
}

/// Outcome of rendering an expression in a requested Python syntax role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RenderMatch {
    /// The expression was rendered cleanly for the requested role.
    Rendered(RenderedText),
    /// The tree does not prove a valid rendering in the requested role.
    Unproven,
}

impl From<Option<RenderedText>> for RenderMatch {
    fn from(value: Option<RenderedText>) -> Self {
        match value {
            Some(text) => Self::Rendered(text),
            None => Self::Unproven,
        }
    }
}

impl From<RenderMatch> for Option<RenderedText> {
    fn from(value: RenderMatch) -> Self {
        match value {
            RenderMatch::Rendered(text) => Some(text),
            RenderMatch::Unproven => None,
        }
    }
}
