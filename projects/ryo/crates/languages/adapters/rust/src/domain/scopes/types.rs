//! The types of the `scopes` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::Position;

/// Whether a function writes a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Namelessness {
    /// A `fn` that writes none: what the parser makes of a broken one.
    Nameless,
    /// Anything else.
    Named,
}

/// The nearest enclosing function of an element, when one exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnclosingFunction {
    /// Enclosed by the function at this position.
    Enclosed(Position),
    /// Not enclosed by any function.
    TopLevel,
}

impl From<Option<Position>> for EnclosingFunction {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Enclosed(position),
            None => Self::TopLevel,
        }
    }
}

impl From<EnclosingFunction> for Option<Position> {
    fn from(value: EnclosingFunction) -> Self {
        match value {
            EnclosingFunction::Enclosed(position) => Some(position),
            EnclosingFunction::TopLevel => None,
        }
    }
}
