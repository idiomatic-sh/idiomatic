//! Exercise the Json renderer and its production format selection.
use super::adapter::RenderJsonAdapter;
use crate::output::render::contract::{Invocation, RenderContractCase};
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer = RenderJsonAdapter::new(run.kit.clone(), run.slot.clone(), run.destination());
    let subject = RenderContractCase {
        renderer,
        format: Format::Json,
        run,
    };
    RenderContractCase::check(&subject);
}
