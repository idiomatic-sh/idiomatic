//! The types of the `references` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use ryo_language::Position;
use ryo_language::Symbol;

/// What a call calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Called {
    /// The element that writes the callee: the path of a call, the name of a method call.
    pub callee: Position,
    /// The name it is called by.
    pub target: Symbol,
}

/// Whether a path is a use of a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Usage {
    /// The outermost path of a use of a name.
    Written,
    /// Part of a longer path, or the path of a `use`.
    Skipped,
}

/// Result of joining the segments of a path into a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathName {
    /// The path wrote at least one segment.
    Named(Symbol),
    /// The path wrote no segments.
    Absent,
}

impl From<Option<Symbol>> for PathName {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Named(symbol),
            None => Self::Absent,
        }
    }
}

impl From<PathName> for Option<Symbol> {
    fn from(value: PathName) -> Self {
        match value {
            PathName::Named(symbol) => Some(symbol),
            PathName::Absent => None,
        }
    }
}

/// Result of identifying the callee of a call or method call expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallTarget {
    /// Resolved a static callee path or method name.
    Target(Called),
    /// No static call target could be read.
    Absent,
}

impl From<Option<Called>> for CallTarget {
    fn from(value: Option<Called>) -> Self {
        match value {
            Some(called) => Self::Target(called),
            None => Self::Absent,
        }
    }
}

impl From<CallTarget> for Option<Called> {
    fn from(value: CallTarget) -> Self {
        match value {
            CallTarget::Target(called) => Some(called),
            CallTarget::Absent => None,
        }
    }
}

/// Result of reading the target name of an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttributeTarget {
    /// Resolved this attribute name.
    Target(Symbol),
    /// No attribute target could be read.
    Absent,
}

impl From<Option<Symbol>> for AttributeTarget {
    fn from(value: Option<Symbol>) -> Self {
        match value {
            Some(symbol) => Self::Target(symbol),
            None => Self::Absent,
        }
    }
}

impl From<AttributeTarget> for Option<Symbol> {
    fn from(value: AttributeTarget) -> Self {
        match value {
            AttributeTarget::Target(symbol) => Some(symbol),
            AttributeTarget::Absent => None,
        }
    }
}
