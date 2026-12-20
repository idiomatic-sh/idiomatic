//! The types of the `bindings` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Position;

/// What a parameter binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    /// The element that stands for the parameter: its name, or the parameter when it has none.
    pub id: Position,
    /// The name; none for a parameter that binds no name.
    pub name: RustSpelling,
}

/// A type written for something: the element annotated and the type as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Annotated {
    /// What is annotated: a bound name, a pattern, a parameter or a function.
    pub owner: Position,
    /// The type written for it.
    pub annotation: Position,
}

/// Whether a kind of node is a pattern, or a part of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Patternness {
    /// It is.
    Pattern,
    /// It is not.
    NotPattern,
}

/// Whether a name pattern is nested in the pattern of a `let`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LetPattern {
    /// It is: it binds one of the names a destructuring `let` binds.
    In,
    /// It is not.
    Outside,
}

/// Whether a name starts as a constant, a unit struct or a variant is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Constness {
    /// It does.
    Constant,
    /// It does not.
    NotConstant,
}

/// Whether a name is `None`, the one name of the prelude that a pattern writes with no path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preludeness {
    /// It is.
    Prelude,
    /// It is not.
    NotPrelude,
}

/// Whether an element is a name in a destructuring `let` that may be a constant and so bind nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PossibleConstant {
    /// It may be one.
    Possible,
    /// It cannot be one.
    Impossible,
}

/// How many arguments a parameter takes: one, or, for the C-variadic `...` of a foreign function, the ones left over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingSpread {
    /// One argument.
    One,
    /// The arguments left over.
    Rest,
}

/// The single `NAME` node bound by a `let` statement or parameter, when its pattern is one name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SingleBoundName {
    /// The pattern binds this single name node.
    Named(Position),
    /// The pattern is a destructuring, wildcard, or otherwise binds no single name.
    Unbound,
}

impl From<Option<Position>> for SingleBoundName {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Named(position),
            None => Self::Unbound,
        }
    }
}

impl From<SingleBoundName> for Option<Position> {
    fn from(value: SingleBoundName) -> Self {
        match value {
            SingleBoundName::Named(position) => Some(position),
            SingleBoundName::Unbound => None,
        }
    }
}

/// The string literal value assigned by a single-name `let`, when present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssignedString {
    /// Assigned this string literal node.
    Literal(Position),
    /// Not assigned a string literal.
    Absent,
}

impl From<Option<Position>> for AssignedString {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Literal(position),
            None => Self::Absent,
        }
    }
}

impl From<AssignedString> for Option<Position> {
    fn from(value: AssignedString) -> Self {
        match value {
            AssignedString::Literal(position) => Some(position),
            AssignedString::Absent => None,
        }
    }
}
