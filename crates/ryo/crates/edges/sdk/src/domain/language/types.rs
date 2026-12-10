//! Concrete [`LanguageRegistrations`] bundle implementing [`LanguageRegistration`].

use core::fmt;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    LanguageBuild, LanguageConnection, LanguageName, LanguageNumber, LanguageRegistration,
    NumberedWalk, ProjectEngine,
};

/// Ordered bundle of registered language providers passed into SDK lint, run, and validate calls.
pub struct LanguageRegistrations<K: Instruments> {
    /// Registered language connections in registration order.
    connections: Vec<LanguageConnection>,
    /// Marker tying the registration handle to the caller's measurement kit type.
    kit: PhantomData<K>,
}

impl<K: Instruments> LanguageRegistrations<K> {
    /// Returns the registered language connections in registration order.
    #[must_use = "inspect or forward the registered language connections"]
    pub(crate) fn registered(&self) -> &[LanguageConnection] {
        &self.connections
    }

    /// Consumes the bundle and returns its registered language connections.
    #[must_use = "pass the registered language connections into language port construction"]
    pub(crate) fn into_registered(self) -> Vec<LanguageConnection> {
        self.connections
    }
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

impl<K: Instruments> LanguageRegistration for LanguageRegistrations<K> {
    type Registered = LanguageNumber;

    fn register<W, I, P>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase,
        I: Instruments,
        P: ProjectEngine + 'static,
    {
        let ordinal =
            LanguageNumber::from(u32::try_from(self.connections.len()).unwrap_or(u32::MAX));
        self.connections
            .push(LanguageConnection::new(name, build, walk, project));
        ordinal
    }
}
