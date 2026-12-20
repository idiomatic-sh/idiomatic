//! Incomplete-read propagation and demanded partial-read helpers for [`super::RuleEvalService`].

use super::super::types::{IncompleteContext, PartialSets};
use super::RuleEvalService;
use crate::completeness::types::RulePartials;
use crate::completeness::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::catalog_snapshot::types::{CapturedName, CatalogView};
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use crate::scan::concepts::file_inputs::types::FileFactCache;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::types::{PartialRead, PartialTarget};
use rustc_hash::FxHashSet;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::{OperatorCall, OperatorName};
use ryo_operators::prepare::types::{BoundSource, PreparedNode, PreparedProgram};
use ryo_operators::steps::types::PlanNodeId;
use ryo_relations::catalog::types::{Relation, RowScope, TreeReading};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;

/// Records one `(input, scope)` pair in `out` if not already present.
fn push_incomplete(
    seen: &mut FxHashSet<IncompleteRead>,
    out: &mut Vec<IncompleteRead>,
    input: PlanNodeId,
    scope: IncompleteScope,
) {
    let entry = IncompleteRead { input, scope };
    if seen.insert(entry) {
        out.push(entry);
    }
}

/// Computes the uncertainty scope for a catalog relation read on `file`.
fn catalog_scope(catalog: &CatalogSnapshot, relation: Relation, file: FileId) -> IncompleteScope {
    if CatalogView::from((catalog, relation)).scope == RowScope::Project {
        IncompleteScope::Repository
    } else {
        IncompleteScope::File(file)
    }
}

/// Indexes `partials` into sets of catalog relations and relation names.
fn build_partial_sets(partials: &[PartialRead]) -> PartialSets {
    let mut catalog: FxHashSet<Relation> = FxHashSet::default();
    let mut named: FxHashSet<RelationName> = FxHashSet::default();
    for partial in partials {
        match PartialTarget::from(&partial.relation) {
            PartialTarget::Catalog(rel) => {
                let _inserted = catalog.insert(rel);
            }
            PartialTarget::Named(name) => {
                let _inserted = named.insert(name.clone());
            }
        }
    }
    PartialSets { catalog, named }
}

impl<Answers, Policy, Op, W, I> RuleEvalService<Answers, Policy, Op, W, I>
where
    Op: OperatorCatalog,
{
    /// Evaluates one bound input source of `node_id` and records any resulting [`IncompleteRead`].
    fn collect_source_incomplete(
        &self,
        source: &BoundSource,
        call: &OperatorCall,
        node_id: PlanNodeId,
        ctx: &IncompleteContext<'_>,
        seen_out: &mut FxHashSet<IncompleteRead>,
        out: &mut Vec<IncompleteRead>,
    ) {
        match source {
            BoundSource::Tree { relation, .. } => {
                if ctx.syntax_rejected == Presence::Present {
                    push_incomplete(seen_out, out, node_id, IncompleteScope::File(ctx.file));
                }
                let rel_name = CapturedName::from((ctx.catalog, *relation)).0;
                if ctx.sets.catalog.contains(relation)
                    || rel_name
                        .as_ref()
                        .is_some_and(|name| ctx.sets.named.contains(name))
                {
                    push_incomplete(
                        seen_out,
                        out,
                        node_id,
                        catalog_scope(ctx.catalog, *relation, ctx.file),
                    );
                }
            }
            BoundSource::Catalog { relation, .. } => {
                let rel_name = CapturedName::from((ctx.catalog, *relation)).0;
                if ctx.sets.catalog.contains(relation)
                    || rel_name
                        .as_ref()
                        .is_some_and(|name| ctx.sets.named.contains(name))
                {
                    push_incomplete(
                        seen_out,
                        out,
                        node_id,
                        catalog_scope(ctx.catalog, *relation, ctx.file),
                    );
                }
                if ctx.syntax_rejected == Presence::Present
                    && CatalogView::from((ctx.catalog, *relation)).tree_reading
                        != TreeReading::Filled
                {
                    push_incomplete(seen_out, out, node_id, IncompleteScope::File(ctx.file));
                }
            }
            BoundSource::Other => {
                if !ctx.sets.named.is_empty() && self.operators.name(call) == OperatorName::Base {
                    push_incomplete(seen_out, out, node_id, IncompleteScope::File(ctx.file));
                }
            }
            BoundSource::Node(_) => {}
        }
    }

    /// Builds [`IncompleteRead`] entries for every partial or syntax-incomplete input reaching `root`.
    pub(super) fn build_incomplete_reads(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        catalog: &CatalogSnapshot,
        file: FileId,
        syntax_rejected: Presence,
        partials: &[PartialRead],
    ) -> Vec<IncompleteRead> {
        if partials.is_empty() && syntax_rejected == Presence::Absent {
            return Vec::new();
        }
        let sets = build_partial_sets(partials);
        let ctx = IncompleteContext {
            catalog,
            file,
            syntax_rejected,
            sets: &sets,
        };
        let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
        let mut stack = vec![root];
        let mut seen_out: FxHashSet<IncompleteRead> = FxHashSet::default();
        let mut out = Vec::new();
        while let Some(node_id) = stack.pop() {
            if !visited.insert(node_id) {
                continue;
            }
            let prepared = PreparedNode::from((plan, node_id));
            for &src in prepared.inputs {
                stack.push(src);
            }
            for source in prepared.sources {
                self.collect_source_incomplete(
                    source,
                    prepared.call,
                    node_id,
                    &ctx,
                    &mut seen_out,
                    &mut out,
                );
            }
        }
        out
    }
}

impl<Answers, Policy, Op, W, I> RuleEvalService<Answers, Policy, Op, W, I>
where
    W: FileInputsServicePort,
{
    /// Appends any catalog partial reads from `cache` for relations in `demanded` that are not yet
    /// present in `partials`, returning `Presence::Present` if at least one was added.
    pub(super) fn collect_demanded_partials<S>(
        &self,
        cache: &FileFactCache<S>,
        demanded: &[Relation],
        partials: &mut RulePartials,
    ) -> Presence
    where
        S: Tables,
    {
        if usize::from(Count::from(cache)) == 0_usize {
            return Presence::Absent;
        }
        let mut added = Presence::Absent;
        for &rel in demanded {
            if self.catalog_words.extend_partials_for(cache, rel, partials) == Presence::Present {
                added = Presence::Present;
            }
        }
        added
    }
}
