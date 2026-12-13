//! Concrete [`LanguageRegistrations`] bundle value type shared across SDK query and validate
//! entries.

use core::fmt;
// ignore: idiomatic.arch/no-concrete-collaborator-in-core - public SDK edge API names default uninstrumented type parameter
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::LanguageConnection;

/// Factories selected once for the walks and their execution services.
#[derive(Clone)]
pub(crate) struct WorkerFactories<K> {
    /// Shared dictionary factory.
    pub(crate) dictionaries: ryo_language::DictionaryFactory<K>,
    /// Shared tree factory.
    pub(crate) trees: ryo_tree::FileTreeFactory<K>,
}

/// Ordered bundle of registered language providers passed into SDK lint, run, and validate calls.
#[derive(Clone)]
pub struct LanguageRegistrations<K: Instruments = InstrumentsOff> {
    /// The caller's instruments shared by language providers and query execution.
    pub(crate) kit: K,
    /// Factories retaining this bundle's instruments.
    pub(crate) workers: WorkerFactories<K>,
    /// Registered language connections in registration order.
    pub(crate) connections: Vec<LanguageConnection<K>>,
}

impl Default for LanguageRegistrations<InstrumentsOff> {
    fn default() -> Self {
        Self::instrumented(InstrumentsOff)
    }
}

impl<K: Instruments> fmt::Debug for LanguageRegistrations<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageRegistrations))
            .field(stringify!(connections), &self.connections.len())
            .finish_non_exhaustive()
    }
}
