//! Exercise the Quiet renderer and its production format selection.
use super::adapter::RenderQuietAdapter;
use crate::output::render::contract::{Invocation, RenderContractCase};
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer = RenderQuietAdapter::new(run.kit.clone(), run.slot.clone());
    let subject = RenderContractCase {
        renderer,
        format: Format::Quiet,
        run,
    };
    RenderContractCase::check(&subject);
}
