//! Python-specific output retained by the selected syntax reader.
use crate::domain::model_view::types::{ParsedModule, PythonScratch};
use crate::settings::Settings;
use ryo_language::Instruments;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort;
/// The worker's type family for native-module-aware syntax readers.
pub(crate) trait SyntaxOutboundPort<I: Instruments>: Sized + Send + Sync + 'static {
    /// Configuration governing both parser diagnostics and lazy semantic reads.
    fn settings(&self) -> Settings;
    /// One bound reader publishes both syntax events and its completed module.
    type Session<'a, T: TreeRead>: From<(&'a Self, &'a mut T, &'a mut PythonScratch)>
        + ReadServicePort
        + ParsedModuleServicePort
    where
        Self: 'a;
}
/// Publish a parsed Python module once while the reader retains its storage.
pub(crate) trait ParsedModuleServicePort {
    /// Borrow the finished table, AST and lazy semantic state.
    fn parsed(&mut self) -> Result<ParsedModule<'_>, WalkError>;
}
