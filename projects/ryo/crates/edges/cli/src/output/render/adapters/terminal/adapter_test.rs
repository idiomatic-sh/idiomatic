//! Exercise the Terminal renderer and its production format selection.

use super::adapter::TerminalRender;
use crate::output::render::contract::Invocation;
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer = TerminalRender::new(run.kit.clone(), run.slot.clone(), None, run.destination());
    let subject = crate::output::render::contract::RenderContractCase {
        renderer: Box::new(renderer),
        format: Format::Terminal,
        run,
    };
    crate::output::render::contract::RenderContractCase::check(&subject);
}
