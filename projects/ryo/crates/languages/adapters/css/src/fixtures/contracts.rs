//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::CssWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::cssparser;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real `cssparser` adapter.
#[must_use = "builds the concrete CSS walk for crate unit tests"]
pub(crate) fn walk() -> CssWalk<WalkPorts<impl SyntaxPort, QuietKit>> {
    CssWalk {
        ports: WalkPorts {
            syntax: cssparser(QuietKit),
            instruments: QuietKit,
        },
    }
}
