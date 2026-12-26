//! Proof of demand and rendering value conversions.
use super::types::{
    ColumnSet, Demand, RenderContext, RenderOutcome, RenderReason, RenderRequest, TextCarriage,
};
use crate::catalog::schema::FunctionColumn;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Position;

#[test]
fn round_trips_render_context_reason_and_demand_values() {
    let context = RenderContext::from(String::from("expr"));
    assert_eq!(context.as_ref(), "expr");
    let request = RenderRequest {
        node: Position::from(0_u32),
        context: &context,
    };
    assert_eq!(request.context.as_ref(), "expr");
    assert_eq!(String::from(context), "expr");

    let reason = RenderReason::from(3_u8);
    assert_eq!(u8::from(reason), 3_u8);
    assert_eq!(
        RenderOutcome::Unsupported(reason),
        RenderOutcome::Unsupported(RenderReason::from(3_u8))
    );

    let columns = ColumnSet(Box::new([ColumnNumber::from(FunctionColumn::Id)]));
    assert_eq!(Demand::Columns(columns.clone()), Demand::Columns(columns));
    assert_eq!(TextCarriage::Carries, TextCarriage::Carries);
}
