//! Exercise the Markdown renderer and its production format selection.
use super::adapter::RenderMarkdownAdapter;
use crate::output::render::contract::{Invocation, RenderContractCase};
use crate::output::render::types::Format;

#[test]
fn render_contract() {
    let run = Invocation::default();
    let renderer = RenderMarkdownAdapter::new(run.kit.clone(), run.slot.clone(), run.destination());
    let subject = RenderContractCase {
        renderer,
        format: Format::Markdown,
        run,
    };
    RenderContractCase::check(&subject);
}
