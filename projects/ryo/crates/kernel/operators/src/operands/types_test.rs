//! Verify shared operator argument wrapper conversions.
use super::types::{CapturedText, ParameterName, SelectItem, SharedItems};
use crate::compare::types::{PlanConstant, PlanExpression};

#[test]
fn round_trips_argument_wrappers() {
    let text = CapturedText {
        group: String::from("g").into(),
        output: String::from("abc").into(),
    };
    assert_eq!(text.group.as_ref(), "g");
    assert_eq!(text.output.as_ref(), "abc");
    let param = ParameterName::from(String::from("p"));
    assert_eq!(param.as_ref(), "p");
    let items = SharedItems::from(vec![SelectItem {
        name: String::from("x").into(),
        value: PlanExpression::Literal(PlanConstant::Text(String::from("v").into())),
    }]);
    assert_eq!(items.as_ref().len(), 1);
    assert!(std::ptr::eq(items.as_ref(), items.clone().as_ref()));
}
