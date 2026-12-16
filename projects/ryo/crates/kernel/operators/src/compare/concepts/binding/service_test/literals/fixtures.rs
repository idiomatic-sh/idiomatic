//! Requests for literal and pattern compilation.
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Function, LiteralText, Scalar};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::CellKind;

/// The work, if any, requested from the predicate compiler.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::compare::concepts::binding::service_test) enum CompilerRequest {
    /// The constant, projected width and pending admission fault of a finished selection.
    Completed {
        value: Option<ScalarCell>,
        width: Option<usize>,
        admission: Option<OperatorFault>,
    },
    Globs(Vec<LiteralText>),
    Literal(Function, LiteralText),
}

/// A reference resolves to a particular source and column, or a literal cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Resolved {
    Column(usize, u32, CellKind),
    Value(CellKind, u64),
    Compound,
}

impl From<&Scalar> for Resolved {
    fn from(value: &Scalar) -> Self {
        match value {
            Scalar::Column(source, index, kind) => {
                Self::Column(usize::from(*source), u32::from(*index), *kind)
            }
            Scalar::Value(kind, word) => Self::Value(*kind, u64::from(*word)),
            Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Or(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => Self::Compound,
        }
    }
}
impl PartialEq<Resolved> for Scalar {
    fn eq(&self, other: &Resolved) -> bool {
        Resolved::from(self) == *other
    }
}
