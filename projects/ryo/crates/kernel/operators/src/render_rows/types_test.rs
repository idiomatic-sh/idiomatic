//! Keep the rendering context borrowed and refusal codes distinct from a missing result.
use super::types::{RenderOutcome, RenderRequest};
use crate::operator_catalog::errors::RenderContext;

#[test]
fn render_request_borrows_the_context_and_preserves_a_refusal() {
    let context = RenderContext::from(String::from("identifier"));
    let request = RenderRequest {
        node: 1_u32.into(),
        context: &context,
    };
    assert!(std::ptr::eq(request.context, &raw const context));
    let refused = RenderOutcome::Unsupported(3_u8.into());
    assert_ne!(refused, RenderOutcome::NotApplicable);
    assert_ne!(refused, RenderOutcome::Unsupported(4_u8.into()));
}
