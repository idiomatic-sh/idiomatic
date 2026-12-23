//! Bind a visitor to its recorder.
use super::super::cursor_visitor::interface::CursorVisitorServicePort;
use super::{interface::FileVisitorServicePort, service::FileVisitorService};
use instrumentation::Instruments;
/// Construct a consumer that can be lent directly to a parser.
pub fn new<V, I>(visitor: V, instruments: I) -> impl FileVisitorServicePort
where
    V: CursorVisitorServicePort,
    I: Instruments,
{
    FileVisitorService::new(visitor, instruments)
}
