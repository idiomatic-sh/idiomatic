//! The types of the model's `resolution` part: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::Position;

/// Whether a definition is in effect where a name is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    /// It is: the read is outside the statement that is still evaluating the definition's value.
    Yes,
    /// It is not yet.
    NotYet,
}

/// Whether the origin of a name that is read is proven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OriginProof {
    /// Nothing between the definition and the read can have changed it.
    Proven,
    /// A wildcard import or a deletion can have changed it.
    Unproven,
}

/// The resolution part of the model, cleared between files.
#[derive(Clone, Debug, Default)]
pub(crate) struct ResolutionModel {
    /// The definition each name expression that is read resolves to; the position of no node when it resolves to none.
    pub resolved: Vec<Position>,
}

/// Namespace lookups for single-name resolution.
#[derive(Clone, Debug)]
pub(super) struct ResolutionInputs<C, D, N> {
    /// Follow global and nonlocal declarations.
    pub(super) declarations: C,
    /// Look up the definitions indexed for a namespace.
    pub(super) definitions: D,
    /// Recognize builtin names.
    pub(super) names: N,
}

/// Outcome of statically resolving a read name to a file definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedBinding {
    /// Resolved to the definition at this syntax position.
    Bound(Position),
    /// Did not resolve to a file definition.
    Unresolved,
}

impl From<Option<Position>> for ResolvedBinding {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Bound(position),
            None => Self::Unresolved,
        }
    }
}

impl From<ResolvedBinding> for Option<Position> {
    fn from(value: ResolvedBinding) -> Self {
        match value {
            ResolvedBinding::Bound(position) => Some(position),
            ResolvedBinding::Unresolved => None,
        }
    }
}
