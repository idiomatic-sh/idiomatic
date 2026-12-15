//! Engine construction inputs.

use crate::scan::service::ScanEnv;
use core::fmt;

/// Policies for evaluating witness programs after filling the required facts.
#[derive(Debug)]
pub struct WitnessRunInputs<G, I> {
    /// Pre-witness guards decide which bindings still require evaluation.
    pub guards: G,
    /// Recorder for evaluating facts and witnesses.
    pub instruments: I,
}

/// Collaborator bundle passed to the scan factory.
pub struct ScanParts<E>
where
    E: ScanEnv,
{
    /// Two-pass file screening driver.
    pub pass: E::ScreeningPass,
    /// Operator graph runner.
    pub run: E::Run,
    /// Table store factory.
    pub stores: E::Stores,
    /// Program binder.
    pub bind: E::Bind,
    /// Shared screen preparer.
    pub prepare_screens: E::PrepareScreens,
    /// Line/column locator.
    pub locate: E::Locate,
    /// Static relation catalog metadata.
    pub catalog: E::Catalog,
    /// Static declared and unknown symbol terms.
    pub terms: E::Terms,
    /// Operator catalog metadata.
    pub operators: E::Operators,
    /// Language symbol table collaborator.
    pub symbols: E::Symbols,
    /// Typed per-language worker opener.
    pub openers: E::Openers,
    /// Measuring adapter.
    pub instruments: E::Instruments,
    /// Per-group dictionary factory.
    pub dictionaries: E::Dictionaries,
    /// Translate symbol columns for this worker.
    pub table: E::Table,
    /// Reusable tree factory.
    pub trees: E::Trees,
}

impl<E> fmt::Debug for ScanParts<E>
where
    E: ScanEnv,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ScanParts))
            .finish_non_exhaustive()
    }
}
