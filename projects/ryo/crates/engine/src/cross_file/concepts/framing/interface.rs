//! The `framing` contract.

use super::types::BoundRequestFacts;
use super::types::FactBindInput;
use super::types::FrameEntryInput;
use super::types::FramedEval;
use super::types::HostBindRequest;
use super::types::ShardScratch;
use super::types::ShardTableCache;
use super::types::WorkPlan;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::joined::types::ShardPaths;
use crate::cross_file::concepts::population::types::ProjectPopulationSlot;
use crate::cross_file::types::CrossFileRun;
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
    /// Fills every host table referenced by `req.binding.hosted` from `req.hosted_suppliers` into `buffers`,
    /// reusing shard-cached immutable host tables (and their lazy column indexes) when available.
    ///
    /// # Errors
    ///
    /// Preserves any original host [`FileRefusal`] or table validation error.
    fn bind_request_hosts_cached<S, H>(
        &self,
        req: &HostBindRequest<'_, H>,
        buffers: &mut impl RunServicePort<S>,
        words: &mut Dictionary,
        table_cache: &mut ShardTableCache<S>,
    ) -> Result<FxHashMap<HostedNumber, S::Table>, FileRefusal>
    where
        S: Tables,
        H: HostTables;
    /// Pre-binds `filesystem.file` and project relations for a cross-file rule evaluation.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if inventory synthesis or path interning fails.
    fn bind_request_facts<S>(
        &self,
        input: &FactBindInput<'_, S>,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
        buffers: &mut impl RunServicePort<S>,
        table_cache: &mut ShardTableCache<S>,
    ) -> Result<BoundRequestFacts<S::Table>, FileRefusal>
    where
        S: Tables;
    /// Numbers inventory, validates admitted paths, binds hosts/frontiers/facts, and validates plan.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if path validation, host/frontier/fact binding, or plan verification fails.
    fn frame_ready_entry<'a, S, H, O, L>(
        &self,
        input: &FrameEntryInput<'a, S, H, O>,
        scratch: &mut ShardScratch<'_, S, L, I, impl RunServicePort<S>>,
    ) -> Result<FramedEval<'a, S>, FileRefusal>
    where
        S: Tables,
        H: HostTables;
}
