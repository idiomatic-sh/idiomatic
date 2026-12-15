//! Construct the component behind its contract.

use super::interface::PrefixMatchServicePort;
use super::service::PrefixMatchService;

/// Bind the selected collaborators for the current syntax pass.
pub(crate) fn new<'a, I, T>(instruments: &'a I, reader: &'a T) -> impl PrefixMatchServicePort + 'a
where
    I: instrumentation::Instruments,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    PrefixMatchService {
        instruments,
        reader,
    }
}
