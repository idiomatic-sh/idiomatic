//! Concrete [`LanguageRegistrations`] bundle value type shared across SDK query and validate
//! entries.

use core::fmt;
use core::marker::PhantomData;
// ignore: idiomatic.arch/no-concrete-collaborator-in-core - public SDK edge API names default uninstrumented type parameter
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::LanguageConnection;

/// Ordered bundle of registered language providers passed into SDK lint, run, and validate calls.
pub struct LanguageRegistrations<K: Instruments = InstrumentsOff> {
    /// Registered language connections in registration order.
    pub(crate) connections: Vec<LanguageConnection>,
    /// Marker tying the registration handle to the caller's measurement kit type.
    kit: PhantomData<K>,
}

impl<K: Instruments> Default for LanguageRegistrations<K> {
    fn default() -> Self {
        Self {
            connections: Vec::new(),
            kit: PhantomData,
        }
    }
}

impl<K: Instruments> Clone for LanguageRegistrations<K> {
    fn clone(&self) -> Self {
        Self {
            connections: self.connections.clone(),
            kit: PhantomData,
        }
    }
}

impl<K: Instruments> fmt::Debug for LanguageRegistrations<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageRegistrations))
            .field(stringify!(connections), &self.connections.len())
            .finish()
    }
}
