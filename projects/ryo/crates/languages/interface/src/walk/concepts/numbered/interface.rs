//! Construct a typed worker against the checked vocabulary of this language.
use crate::connection::concepts::typed_reader::interface::TypedReaderServicePort;
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::connection::errors::WalkError;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use core::fmt::Debug;

/// A language with a checked grammar and a frozen base dictionary.
pub trait NumberedServicePort: WalkEngineServicePort {
    /// Worker implementation selected for the lifetime of this registration.
    type Worker: WalkProviderServicePort;
    /// Typed worker reader with scratch storage owned by this reader alone.
    type Typed<'a>: TypedReaderServicePort + Debug
    where
        Self: 'a;
    /// Check a fresh worker against the registered grammar.
    /// # Errors
    /// A changed vocabulary or configuration cannot share the stored base.
    fn try_worker(&self) -> Result<Self::Worker, WalkError>;
    /// Open a reader that releases syntax storage after each visit.
    fn open_typed(&self) -> Self::Typed<'_>;
}
