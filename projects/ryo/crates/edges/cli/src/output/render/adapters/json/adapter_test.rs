//! Exercise the Json renderer and its production format selection.

use super::adapter::JsonRender;
use crate::output::render::contract::Invocation;
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer = JsonRender::new(run.kit.clone(), run.slot.clone(), run.destination());
    let subject = crate::output::render::contract::RenderContractCase {
        renderer: Box::new(renderer),
        format: Format::Json,
        run,
    };
    crate::output::render::contract::RenderContractCase::check(&subject);
}
