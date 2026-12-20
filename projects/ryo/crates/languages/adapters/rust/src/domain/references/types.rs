//! The types of the `references` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Position;

/// What a call calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Called {
    /// The element that writes the callee: the path of a call, the name of a method call.
    pub callee: Position,
    /// The name it is called by.
    pub target: RustSpelling,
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
    Named(RustSpelling),
    /// The path wrote no segments.
    Absent,
}

impl From<Option<RustSpelling>> for PathName {
    fn from(value: Option<RustSpelling>) -> Self {
        match value {
            Some(symbol) => Self::Named(symbol),
            None => Self::Absent,
        }
    }
}

impl From<PathName> for Option<RustSpelling> {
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
    Target(RustSpelling),
    /// No attribute target could be read.
    Absent,
}

impl From<Option<RustSpelling>> for AttributeTarget {
    fn from(value: Option<RustSpelling>) -> Self {
        match value {
            Some(symbol) => Self::Target(symbol),
            None => Self::Absent,
        }
    }
}

impl From<AttributeTarget> for Option<RustSpelling> {
    fn from(value: AttributeTarget) -> Self {
        match value {
            AttributeTarget::Target(symbol) => Some(symbol),
            AttributeTarget::Absent => None,
        }
    }
}
