//! The `framing` contract.

use super::types::BoundRequestFacts;
use super::types::FactBindInput;
use super::types::FrameEntryInput;
use super::types::FramedEval;
use super::types::HostBindRequest;
use super::types::ShardScratch;
use super::types::ShardTableCache;
use super::types::WorkPlan;
use crate::cross_file::concepts::joined::interface::JoinedServicePort;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::joined::types::ShardPaths;
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::types::CrossFileRun;
use crate::cross_file::types::ProjectPopulationSlot;
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::errors::FileRefusal;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::interface::RunServicePort;

use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait FramingServicePort<I: Instruments>: Send + Sync {
    /// Selected table and operator input bindings.
    type Joined: JoinedServicePort;
    /// Borrow the joined table synthesis policy.
    fn joined(&self) -> &Self::Joined;
    /// Collects project-scope catalog relations read by `rule` in `programs`.
    fn project_relations_for_rule(&self, programs: &Programs, rule: RuleOrdinal) -> Vec<Relation>;
    /// Gathers flat work entries, counts frontier/block readers, and groups deterministically by
    /// `(load_index, rule, binding)`.
    fn plan_work_groups<S, H, O>(
        &self,
        run: &CrossFileRun<'_, H, O>,
        request_pop_slots: &[ProjectPopulationSlot],
        joined: &JoinedHandovers<S>,
    ) -> WorkPlan
    where
        S: Tables;
    /// Bind one hosts pass to the worker.
    type Hosts<'a, S, W, H>: From<(&'a Self, (&'a mut W, &'a HostBindRequest<'a, H>))>
        + BoundHostsServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a,
        H: HostTables + 'a;
    /// Bind one facts pass to the worker.
    type Facts<'a, S, W>: From<(&'a Self, (&'a mut W, &'a mut ShardTableCache<S>))>
        + BoundFactsServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a;
    /// Bind one frame pass to the worker.
    type Frame<'a, 'r, 'p, S, W, H, O, L, HRet>: From<(
            &'a Self,
            (
                &'a mut ShardScratch<'p, S, L, I, W>,
                &'a FrameEntryInput<'r, S, H, O>,
                &'a HRet,
            ),
        )> + FrameEntryServicePort<'r, S>
    where
        Self: 'a,
        'r: 'a,
        'p: 'a,
        S: Tables + 'r,
        W: RunServicePort<S> + 'a,
        H: HostTables + 'r,
        O: 'r,
        L: 'a,
        HRet: HandoverRetentionServicePort<S> + 'a,
        I: 'a;
}
/// Execute the selected worker pass.
pub trait BoundHostsServicePort<S: Tables> {
    /// Fills every host table referenced by `req.binding.hosted` from `req.hosted_suppliers` into `buffers`,
    /// reusing shard-cached immutable host tables (and their lazy column indexes) when available.
    ///
    /// # Errors
    ///
    /// Preserves any original host [`FileRefusal`] or table validation error.
    fn bind_request_hosts_cached(
        self,
        words: &mut Dictionary,
        table_cache: &mut ShardTableCache<S>,
    ) -> Result<FxHashMap<HostedNumber, S::Table>, FileRefusal>;
}
/// Execute the selected worker pass.
pub trait BoundFactsServicePort<S: Tables> {
    /// Release all retained tables and reset the shard cache after the last request.
    fn release_cached_tables(self);
    /// Pre-binds `filesystem.file` and project relations for a cross-file rule evaluation.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if inventory synthesis or path interning fails.
    fn bind_request_facts(
        self,
        input: &FactBindInput<'_, S>,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
    ) -> Result<BoundRequestFacts<S::Table>, FileRefusal>;
}
/// Execute the selected worker pass.
pub trait FrameEntryServicePort<'r, S: Tables> {
    /// Numbers inventory, validates admitted paths, binds hosts/frontiers/facts, and validates plan.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if path validation, host/frontier/fact binding, or plan verification fails.
    fn frame_ready_entry(self) -> Result<FramedEval<'r, S>, FileRefusal>;
}
