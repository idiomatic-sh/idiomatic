//! Schema conversion tests for `FlowOperator`, `SyntaxPropertyMask`, and `MultiValuedFields`.

use super::errors::UnknownFlowOperator;
use super::schema::{FlowOperator, FlowOperatorSpelling, OptionalFlowOperatorSpelling};

#[test]
fn flow_operator_spellings_round_trip_and_reject_unknown() {
    let operators = [
        FlowOperator::LogicalOr,
        FlowOperator::LogicalAnd,
        FlowOperator::NullishCoalescing,
        FlowOperator::Equal,
        FlowOperator::NotEqual,
        FlowOperator::StrictEqual,
        FlowOperator::StrictNotEqual,
        FlowOperator::Less,
        FlowOperator::LessEqual,
        FlowOperator::Greater,
        FlowOperator::GreaterEqual,
        FlowOperator::Add,
        FlowOperator::Sub,
        FlowOperator::Mul,
        FlowOperator::Div,
        FlowOperator::Rem,
        FlowOperator::Exp,
        FlowOperator::BitAnd,
        FlowOperator::BitOr,
        FlowOperator::BitXor,
        FlowOperator::ShiftLeft,
        FlowOperator::ShiftRight,
        FlowOperator::UnsignedShiftRight,
        FlowOperator::In,
        FlowOperator::Instanceof,
        FlowOperator::Assign,
        FlowOperator::AddAssign,
        FlowOperator::SubAssign,
        FlowOperator::MulAssign,
        FlowOperator::DivAssign,
        FlowOperator::RemAssign,
        FlowOperator::ExpAssign,
        FlowOperator::ShiftLeftAssign,
        FlowOperator::ShiftRightAssign,
        FlowOperator::UnsignedShiftRightAssign,
        FlowOperator::BitAndAssign,
        FlowOperator::BitOrAssign,
        FlowOperator::BitXorAssign,
        FlowOperator::LogicalOrAssign,
        FlowOperator::LogicalAndAssign,
        FlowOperator::NullishCoalescingAssign,
        FlowOperator::Not,
        FlowOperator::BitNot,
        FlowOperator::Typeof,
        FlowOperator::Void,
        FlowOperator::Delete,
        FlowOperator::Increment,
        FlowOperator::Decrement,
    ];
    for op in operators {
        let spelling = FlowOperatorSpelling::from(op);
        assert_eq!(op.to_string(), spelling.as_ref());
        assert_eq!(FlowOperator::try_from(spelling), Ok(op));
        assert_eq!(
            FlowOperator::try_from(OptionalFlowOperatorSpelling::from(spelling.as_ref())),
            Ok(op)
        );
    }

    assert_eq!(
        FlowOperatorSpelling::from(FlowOperator::Absent).as_ref(),
        ""
    );
    assert_eq!(FlowOperator::Absent.to_string(), "");
    assert_eq!(
        FlowOperator::try_from(OptionalFlowOperatorSpelling::from("")),
        Ok(FlowOperator::Absent)
    );
    assert_eq!(
        FlowOperator::try_from(FlowOperatorSpelling::from("")),
        Err(UnknownFlowOperator)
    );
    assert_eq!(
        FlowOperator::try_from(FlowOperatorSpelling::from("bogus")),
        Err(UnknownFlowOperator)
    );
    assert_eq!(
        FlowOperator::try_from(OptionalFlowOperatorSpelling::from("bogus")),
        Err(UnknownFlowOperator)
    );
    assert_eq!(super::types::LanguageName::from("alpha").as_ref(), "alpha");
}
