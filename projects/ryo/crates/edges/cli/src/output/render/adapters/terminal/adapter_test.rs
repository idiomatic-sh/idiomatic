//! Exercise the Terminal renderer and its production format selection.
use super::adapter::RenderTerminalAdapter;
use crate::output::render::contract::{Invocation, RenderContractCase};
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer =
        RenderTerminalAdapter::new(run.kit.clone(), run.slot.clone(), None, run.destination());
    let subject = RenderContractCase {
        renderer,
        format: Format::Terminal,
        run,
    };
    RenderContractCase::check(&subject);
}
