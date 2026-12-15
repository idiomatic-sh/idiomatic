//! Bind the `postcard` adapter to the Rust provider.

use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;

/// The `postcard` notes adapter.
#[must_use = "wire the adapter into its consumer"]
pub(crate) fn new(kit: impl Instruments) -> impl NotesOutboundPort {
    super::adapter::NotesPostcardAdapter::new(kit)
}
