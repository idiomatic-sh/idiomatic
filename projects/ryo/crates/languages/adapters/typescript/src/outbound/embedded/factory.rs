// ignore: idiomatic.arch/idiomatic-rust/variants-benched - embedded adapters are two complementary single-file component formats (Vue SFC, Svelte SFC) composed together, not competing variants of one format
//! Builds the embedded adapters, one function each. A factory builds nothing else, chooses nothing, and is called only by an edge.

use super::adapters::svelte::adapter::EmbeddedSvelteAdapter;
use super::adapters::vue::adapter::EmbeddedVueAdapter;

/// The adapter that reads the blocks of one single-file component format.
#[must_use = "constructs the Vue embedded script adapter"]
pub(crate) fn vue<I>(instruments: I) -> impl super::interface::EmbeddedOutboundPort
where
    I: ryo_language::Instruments,
{
    EmbeddedVueAdapter { instruments }
}

/// The adapter that reads the blocks of another single-file component format.
#[must_use = "constructs the Svelte embedded script adapter"]
pub(crate) fn svelte<I>(instruments: I) -> impl super::interface::EmbeddedOutboundPort
where
    I: ryo_language::Instruments,
{
    EmbeddedSvelteAdapter { instruments }
}
