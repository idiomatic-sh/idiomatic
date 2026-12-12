//! The `down` use case: every record the last check found fixed, dropped or lowered in one operation, each new
//! violation an in-source ignore suppresses recorded as suppressed, each rename projection the check cannot carry
//! dropped from its old path, and each record whose code moved to another file carried there. No tool runs: the check's report is read, and refused when a file it fingerprinted has changed.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::errors::DownError;
use super::interface::DownUseCase;
use super::types::{DownReport, DownRequest};
use crate::application::accepted_state::service::AcceptedState;
use crate::application::cached_report::service::CachedReport;
use crate::domain::ratchet::service::{accepting, lowering};
use crate::domain::ratchet::types::{Compaction, Writing};
use crate::outbound::check_store::interface::CheckStorePort;
use crate::outbound::clock::interface::ClockPort;
use crate::outbound::lock::interface::LockPort;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::repository::interface::RepositoryPort;
use asymptote_values::domain::judgement::service::compare;
use asymptote_values::domain::judgement::types::Status;
use asymptote_values::domain::operations::constants::COMPACT_AT;
use asymptote_values::domain::operations::service::{fold_with, settled, shape, snapshot};
use asymptote_values::domain::operations::types::{MeasureKey, Operation, Provenance, Shape};
use asymptote_values::domain::perf::service::{higher_is_better, resolved};
use asymptote_values::domain::renames::service::{relocate, split};
use asymptote_values::domain::renames::types::{Carried, Head, Projection};
use asymptote_values::domain::reports::service::{measured, observed};
use asymptote_values::domain::reports::types::Observed;
use asymptote_values::domain::violations::service::{keys, within};
use asymptote_values::domain::violations::types::{Key, Suppression, ToolId, Violation, Within};

/// The ports `down` reaches the outside through.
#[derive(Debug)]
pub struct DownPorts {
    /// The product's `asymptote.toml`.
    pub manifest: Arc<dyn ManifestPort>,
    /// The lock.
    pub lock: Arc<dyn LockPort>,
    /// Preparation of accepted state over the injected operation and history ports.
    pub accepted: AcceptedState,
    /// Freshness of the retained report over the injected input ports.
    pub report: CachedReport,
    /// The kept report and fold.
    pub store: Arc<dyn CheckStorePort>,
    /// Git.
    pub repository: Arc<dyn RepositoryPort>,
    /// Today, the day a new ignore is recorded on.
    pub clock: Arc<dyn ClockPort>,
}

/// `down`, over the ports the edge injects.
#[derive(Debug)]
pub struct DownUseCaseImpl {
    /// The outside `down` reaches: the manifest, the lock, the kept report, the cache and git.
    ports: DownPorts,
}

impl DownUseCaseImpl {
    /// `down` over the ports the edge injects.
    #[must_use]
    pub const fn new(ports: DownPorts) -> Self {
        Self { ports }
    }

    /// Replaces the lock's operations with a snapshot once it holds `COMPACT_AT` of them, when every rename
    /// projection is carried, so a snapshot loses none: the lock's files stay bounded, and a snapshot is written every
    /// `COMPACT_AT` operations, never with every write.
    fn compact(
        &self,
        carried: &Carried,
        higher: &BTreeSet<MeasureKey>,
    ) -> Result<Compaction, DownError> {
        if !carried.unmatched.is_empty() || self.ports.lock.listing()?.files.len() < COMPACT_AT {
            return Ok(Compaction::Unchanged);
        }
        let operations = self.ports.lock.read()?.0;
        let folded = fold_with(&operations, higher)?;
        if shape(&operations, &folded) == Shape::Compacted
            || settled(&operations) == Shape::Compacted
        {
            return Ok(Compaction::Unchanged);
        }
        self.ports
            .lock
            .compact(&snapshot(&operations, &folded, &folded.records))?;
        Ok(Compaction::Snapshot)
    }
}

impl DownUseCase for DownUseCaseImpl {
    fn down(&self, request: DownRequest) -> Result<DownReport, DownError> {
        let root = self.ports.manifest.find(&request.start)?;
        let stored = self.ports.store.load();
        let head = self.ports.repository.head()?;
        let report = self.ports.report.current(&stored, &head)?;
        let tools = self.ports.manifest.read(&root)?.tools;
        let higher = higher_is_better(&tools);
        let folded = self.ports.accepted.folded_with(&higher)?;
        let Projection {
            records,
            migrations,
        } = self.ports.accepted.projected(&head, &folded)?;
        let selected = |tool: &ToolId| request.tools.is_empty() || request.tools.contains(tool);
        let unselected_migrations = migrations
            .iter()
            .any(|migration| !selected(&migration.original.key.tool));
        let records: Vec<_> = records
            .into_iter()
            .filter(|record| selected(&record.key.tool))
            .collect();
        let migrations: Vec<_> = migrations
            .into_iter()
            .filter(|migration| selected(&migration.original.key.tool))
            .collect();
        let Observed { violations, runs } = observed(&report);
        let violations: Vec<Violation> = violations
            .into_iter()
            .filter(|violation| selected(&violation.tool))
            .collect();
        let runs: Vec<_> = runs.into_iter().filter(|run| selected(&run.tool)).collect();
        let outcome = compare(&violations, &records, &runs);
        let seen: BTreeSet<Key> = keys(&violations);
        let carried = relocate(
            split(&migrations, &seen, &outcome),
            &outcome,
            &records,
            &head,
            &|key| self.ports.lock.id(key),
        );
        let lowered = lowering(&outcome, &carried);
        let persisted = &lowered.changes;
        // A new violation an in-source ignore suppresses is resolved: it is recorded, as suppressed, with the drained.
        let ignored: Vec<Violation> = outcome
            .new
            .iter()
            .filter(|violation| {
                matches!(violation.suppression, Suppression::Suppressed(_))
                    && within(&violation.path) == Within::Inside
            })
            .cloned()
            .collect();
        let revision = match &head {
            Head::Commit(revision) => Provenance::At(revision.clone()),
            Head::Detached => Provenance::Unknown,
        };
        let lock = &self.ports.lock;
        let recorded = accepting(
            &records,
            &ignored,
            &revision,
            &self.ports.clock.today(),
            None,
            &|key| lock.id(key),
        )
        .records;
        let ran: Vec<_> = runs
            .iter()
            .filter(|run| run.status == Status::Completed)
            .map(|run| run.tool.clone())
            .collect();
        let perf = resolved(&measured(&report.scanned), &folded.perf, &ran);
        let mut compaction = Compaction::Unchanged;
        if request.writing == Writing::Write
            && !(persisted.added.is_empty()
                && persisted.removed.is_empty()
                && perf.is_empty()
                && recorded.is_empty())
        {
            self.ports.lock.append(&Operation {
                parents: folded.heads.clone(),
                covers: Vec::new(),
                accepted: persisted.added.iter().chain(&recorded).cloned().collect(),
                removed: persisted.removed.clone(),
                perf: Vec::new(),
                perf_removed: perf.iter().map(|record| record.key.clone()).collect(),
            })?;
            // The projections the run cannot carry were just dropped, so a snapshot loses none unless unselected tools
            // still carry pending rename projections.
            if !unselected_migrations {
                compaction = self.compact(&Carried::default(), &higher)?;
            }
        }
        Ok(DownReport {
            root,
            dropped: lowered.dropped,
            lowered: lowered.lowered,
            recorded,
            perf,
            compaction,
            writing: request.writing,
        })
    }
}
