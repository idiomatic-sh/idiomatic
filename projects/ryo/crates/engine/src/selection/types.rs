//! Engine construction inputs.
use crate::completeness::types::CompletenessParts;
use crate::scan::service::ScanEnv;
use core::fmt::{Debug, Formatter, Result as FmtResult};

/// Policies for evaluating witness programs after filling the required facts.
#[derive(Debug)]
pub struct WitnessRunInputs<G, I> {
    /// Pre-witness guards decide which bindings still require evaluation.
    pub guards: G,
    /// Recorder for evaluating facts and witnesses.
    pub instruments: I,
}

/// Collaborator bundle passed to the scan factory.
pub struct ScanParts<E, Pass, Policy>
where
    E: ScanEnv,
{
    /// Two-pass file screening driver.
    pub pass: Pass,
    /// Runner, operator catalog and absence classifier selected for this scan.
    pub completeness: CompletenessParts<E::Run, Policy, E::Operators>,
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

impl<E, Pass, Policy> Debug for ScanParts<E, Pass, Policy>
where
    E: ScanEnv,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanParts))
            .finish_non_exhaustive()
    }
}

/// The screen, language and table collaborators selected for one worker.
#[derive(Debug)]
pub struct ScreeningPassInputs<Sc, Sym, D, Tab, Lookup, Kit> {
    /// Chosen contents and checks policy.
    pub screen: Sc,
    /// Read per-file symbol values.
    pub symbols: Sym,
    /// Resolve shared words.
    pub dictionaries: D,
    /// Map file columns.
    pub table: Tab,
    /// Read per-file syntax properties.
    pub lookup: Lookup,
    /// Record pass events.
    pub instruments: Kit,
}
