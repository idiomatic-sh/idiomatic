//! Exercise the Quiet renderer and its production format selection.

use super::adapter::QuietRender;
use crate::output::render::contract::Invocation;
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer = QuietRender::new(run.kit.clone(), run.slot.clone());
    let subject = crate::output::render::contract::RenderContractCase {
        renderer: Box::new(renderer),
        format: Format::Quiet,
        run,
    };
    crate::output::render::contract::RenderContractCase::check(&subject);
}
