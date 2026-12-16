//! Determine the input a scalar needs before attempting a file-wide rejection.
use crate::compare::types::Scalar;
use crate::operands::types::FileDomain;
use ryo_table::table::types::CellKind;

/// The narrowest input that supplies every column referenced by an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EvaluationScope {
    /// All columns, if any, equal the open file.
    File,
    /// At least one column requires a value from the current row.
    Row,
}

impl From<(&Scalar, FileDomain)> for EvaluationScope {
    fn from((term, domain): (&Scalar, FileDomain)) -> Self {
        let needs_row = |operand: &Scalar| Self::from((operand, domain)) == Self::Row;
        let row_required = match term {
            Scalar::Value(..) => false,
            Scalar::Column(_, _, kind) => {
                domain != FileDomain::SingleFileClean || *kind != CellKind::File
            }
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => needs_row(left) || needs_row(right),
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                needs_row(inner)
            }
            Scalar::Member(inner, items, _) => needs_row(inner) || items.iter().any(needs_row),
            Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
                items.iter().any(needs_row)
            }
        };
        if row_required { Self::Row } else { Self::File }
    }
}
