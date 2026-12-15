//! Cell-budget accounting, `EvaluatedMemo` lookup/admission via `same_rows`, and `NodeReuseMemo`
//! seeding via `FileBuffers::seed`.

use super::types::{
    CarriedMemoTable, EvaluatedMemo, HostedMemoTable, MemoAdmission, MemoCandidate,
    NodeReuseCandidate, NodeReuseMemo, ProjectMemoTable, RememberedEvaluation, RememberedNode,
    ReuseDeps, ReuseDisposition, ReuseKey, ReuseToggle,
};
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::cross_file::constants::{
    ANSWER_ROW_LIMIT, ENTRY_CELL_LIMIT, REUSE_ENTRY_LIMIT, REUSE_NODE_CELL_LIMIT,
    SESSION_CELL_LIMIT,
};
use crate::cross_file::types::CrossFileCount;
use crate::scan::concepts::outcomes::types::BindingPlace;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{FileBuffers, PlanNodeId, PreparedProgram, RuleOrdinal};
use ryo_programs::{ProgramBase, Programs};
use ryo_relations::{
    catalog::interface::Catalog, catalog::interface::RelationsItem as _,
    catalog::types::FilesystemFile,
};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::types::{Count, PopulationEquality, RowCount},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use std::sync::Arc;

impl ReuseDeps {
    /// Empty dependency mask (pure constant node).
    pub(crate) const NONE: Self = Self(0_u8);
    /// Node depends on host tables.
    pub(crate) const HOST: Self = Self(1_u8);
    /// Node depends on the file inventory (`filesystem.file`).
    pub(crate) const INVENTORY: Self = Self(2_u8);
    /// Node depends on variable carried/project inputs (not reuse-safe).
    pub(crate) const VARIABLE: Self = Self(4_u8);
    /// Node was already restored from carried inputs in this request.
    pub(crate) const RESTORED: Self = Self(8_u8);

    /// Combines two dependency masks.
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Classifies how this dependency mask participates in [`NodeReuseMemo`].
    pub(crate) const fn disposition(self) -> ReuseDisposition {
        if (self.0 & (Self::VARIABLE.0 | Self::RESTORED.0)) != 0_u8 {
            ReuseDisposition::Unreusable
        } else if self.0 == 0_u8 {
            ReuseDisposition::Constant
        } else if (self.0 & Self::HOST.0) == 0_u8 {
            ReuseDisposition::InventoryOnly
        } else {
            ReuseDisposition::HostScoped
        }
    }
}

impl<S> NodeReuseMemo<S>
where
    S: Tables,
{
    /// Creates a new reuse memo, enabled only when `request_count > 1`.
    #[must_use = "Pass NodeReuseMemo across requests in the same program group."]
    pub(crate) fn new(request_count: Count) -> Self {
        Self {
            toggle: if usize::from(request_count) > 1_usize {
                ReuseToggle::Enabled
            } else {
                ReuseToggle::Disabled
            },
            rows: FxHashMap::default(),
            entry_count: Count::from(0_usize),
        }
    }
}

/// Sub-service owning the injected catalog to identify reusable intermediate plan nodes.
#[derive(Debug)]
pub(crate) struct RepeatsService<Cat, I> {
    /// Shared relation catalog metadata.
    catalog: Arc<Cat>,
    /// Production measurement adapter.
    instruments: I,
}

impl<Cat, I> RepeatsService<Cat, I>
where
    Cat: Catalog,
    I: Instruments,
{
    /// Constructs a repeats analysis service owning `catalog`.
    pub(crate) const fn new(catalog: Arc<Cat>, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }

    /// Offers a freshly evaluated table to the group memo and counts accepted entries.
    pub(crate) fn admit_evaluation<S>(
        &self,
        memo: &mut EvaluatedMemo<S>,
        buffers: &mut FileBuffers<S>,
        candidate: &MemoCandidate<'_, S>,
    ) -> MemoAdmission
    where
        S: Tables,
    {
        let start = self
            .instruments
            .enter(concat!(module_path!(), stringify!(::admit_evaluation)).into());
        let admission = try_remember(memo, buffers, candidate);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::from(admission == MemoAdmission::Admitted)),
            }],
        );
        admission
    }

    /// Computes per-node dependency bitmasks for all demanded nodes in `plan` rooted at `root`.
    ///
    /// Any non-root demanded node whose mask contains neither `VARIABLE` nor `RESTORED` can safely
    /// be seeded from and stored into [`NodeReuseMemo`] across requests in the same group.
    pub(crate) fn compute_reusable_nodes(
        &self,
        programs: &Programs,
        rule: RuleOrdinal,
        plan: &PreparedProgram,
        root: PlanNodeId,
        carried_nodes: &FxHashSet<PlanNodeId>,
    ) -> Vec<NodeReuseCandidate> {
        let mut demanded = Vec::new();
        let mut visited = FxHashSet::default();
        let mut stack = vec![(root, false)];
        while let Some((node, done)) = stack.pop() {
            if done {
                demanded.push(node);
                continue;
            }
            if !visited.insert(node) {
                continue;
            }
            stack.push((node, true));
            if carried_nodes.contains(&node) {
                continue;
            }
            for &src in ryo_operators::prepare::service::inputs(plan, node) {
                if !visited.contains(&src) {
                    stack.push((src, false));
                }
            }
        }

        let fs_file_name: &str = self.catalog.name(FilesystemFile::relation()).into();
        let bases: &[ProgramBase] = ryo_programs::bases(programs, rule);
        let mut base_by_node: FxHashMap<PlanNodeId, &str> = FxHashMap::default();
        for base in bases {
            let _prev = base_by_node.insert(base.node, base.name.as_ref());
        }

        let mut masks: FxHashMap<PlanNodeId, ReuseDeps> = FxHashMap::default();
        let mut reusable = Vec::new();
        for node in demanded {
            let node_inputs = ryo_operators::prepare::service::inputs(plan, node);
            let mask = if carried_nodes.contains(&node) {
                ReuseDeps::RESTORED
            } else if let Some(&name) = base_by_node.get(&node) {
                if name == fs_file_name {
                    ReuseDeps::INVENTORY
                } else {
                    ReuseDeps::VARIABLE
                }
            } else if node_inputs.is_empty() {
                ReuseDeps::HOST
            } else {
                let mut combined = ReuseDeps::NONE;
                for &src in node_inputs {
                    combined =
                        combined.union(masks.get(&src).copied().unwrap_or(ReuseDeps::VARIABLE));
                }
                combined
            };
            let _prev = masks.insert(node, mask);
            if node != root && mask.disposition() != ReuseDisposition::Unreusable {
                reusable.push(NodeReuseCandidate { node, deps: mask });
            }
        }
        reusable
    }
}

/// Computes the cell charge for one stored table: `rows.saturating_mul(width.max(1))`,
/// ensuring zero-width or file-only tables still charge at least one cell per row.
#[must_use = "Sum cell_charge across all input populations and project tables."]
pub(crate) fn cell_charge(rows: RowCount, width: Count) -> Count {
    Count::from(usize::from(rows).saturating_mul(usize::from(width).max(1_usize)))
}

/// Sums saturating cell charges across carried inputs, project tables, and host tables without
/// reading any cells.
pub(crate) fn total_input_charge<S>(
    buffers: &mut FileBuffers<S>,
    inputs: &[CarriedMemoTable<S::Table>],
    project: &[ProjectMemoTable<S::Table>],
    hosted: &[HostedMemoTable<S::Table>],
) -> Count
where
    S: Tables,
{
    let mut total = 0_usize;
    for entry in inputs {
        let reader = ryo_operators::run::service::read(buffers, &entry.table);
        total = total.saturating_add(usize::from(cell_charge(reader.rows(), reader.width())));
    }
    for entry in project {
        let reader = ryo_operators::run::service::read(buffers, &entry.table);
        total = total.saturating_add(usize::from(cell_charge(reader.rows(), reader.width())));
    }
    for entry in hosted {
        let reader = ryo_operators::run::service::read(buffers, &entry.table);
        total = total.saturating_add(usize::from(cell_charge(reader.rows(), reader.width())));
    }
    Count::from(total)
}

/// Checks whether two ordered host-table slices have identical ordinals and row populations.
fn hosted_tables_match<S>(
    buffers: &FileBuffers<S>,
    left: &[HostedMemoTable<S::Table>],
    right: &[HostedMemoTable<S::Table>],
) -> PopulationEquality
where
    S: Tables,
{
    if left.len() == right.len()
        && left.iter().zip(right.iter()).all(|(lhs, rhs)| {
            lhs.number == rhs.number
                && ryo_operators::run::service::same_rows(buffers, &lhs.table, &rhs.table)
                    == PopulationEquality::Same
        })
    {
        PopulationEquality::Same
    } else {
        PopulationEquality::Different
    }
}

/// Looks up a previously remembered emit output matching `scope`, `inputs`, `project`, and `hosted`
/// via `Tables::same_rows`.
pub(crate) fn find_evaluated<S>(
    memo: &mut EvaluatedMemo<S>,
    buffers: &FileBuffers<S>,
    scope: WorkScope,
    inputs: &[CarriedMemoTable<S::Table>],
    project: &[ProjectMemoTable<S::Table>],
    hosted: &[HostedMemoTable<S::Table>],
) -> Option<S::Table>
where
    S: Tables,
{
    let bucket = memo.entries.get(&scope)?;
    for entry in bucket {
        if entry.inputs.len() != inputs.len()
            || entry.project.len() != project.len()
            || hosted_tables_match(buffers, &entry.hosted, hosted) != PopulationEquality::Same
        {
            continue;
        }
        let inputs_match = entry.inputs.iter().zip(inputs.iter()).all(|(left, right)| {
            left.input == right.input
                && ryo_operators::run::service::same_rows(buffers, &left.table, &right.table)
                    == PopulationEquality::Same
        });
        if !inputs_match {
            continue;
        }
        let project_match = entry
            .project
            .iter()
            .zip(project.iter())
            .all(|(left, right)| {
                left.input == right.input
                    && ryo_operators::run::service::same_rows(buffers, &left.table, &right.table)
                        == PopulationEquality::Same
            });
        if project_match {
            memo.hits = Count::from(usize::from(memo.hits).saturating_add(1_usize));
            return Some(entry.output.clone());
        }
    }
    None
}

/// Offers one finished emit output to [`EvaluatedMemo`] subject to the `4,096` per-entry cell cap,
/// `16,384` session cell cap, and `32` answer row cap. Every admitted entry charges at least `1`
/// cell so empty-input entries cannot accumulate unboundedly.
#[must_use = "Inspect MemoAdmission when verifying budget caps."]
pub(crate) fn try_remember<S>(
    memo: &mut EvaluatedMemo<S>,
    buffers: &mut FileBuffers<S>,
    candidate: &MemoCandidate<'_, S>,
) -> MemoAdmission
where
    S: Tables,
{
    if usize::from(candidate.answer_rows) > ANSWER_ROW_LIMIT {
        return MemoAdmission::Rejected;
    }
    let charge = usize::from(total_input_charge(
        buffers,
        candidate.inputs,
        candidate.project,
        candidate.hosted,
    ))
    .max(1_usize);
    let current = usize::from(memo.cells);
    if charge > ENTRY_CELL_LIMIT || current.saturating_add(charge) > SESSION_CELL_LIMIT {
        return MemoAdmission::Rejected;
    }
    memo.cells = Count::from(current.saturating_add(charge));
    memo.entries
        .entry(candidate.scope)
        .or_default()
        .push(RememberedEvaluation {
            inputs: candidate.inputs.to_vec(),
            project: candidate.project.to_vec(),
            hosted: candidate.hosted.to_vec(),
            output: candidate.output.clone(),
        });
    MemoAdmission::Admitted
}

/// Normalizes a [`WorkScope`] according to a node's dependency bits.
fn normalize_reuse_scope(deps: ReuseDeps, mut scope: WorkScope) -> WorkScope {
    match deps.disposition() {
        ReuseDisposition::Constant => WorkScope {
            binding: BindingPlace(Count::from(0_usize)),
            inventory: Count::from(0_usize),
            files: Count::from(0_usize),
        },
        ReuseDisposition::InventoryOnly => {
            scope.binding = BindingPlace(Count::from(0_usize));
            scope
        }
        ReuseDisposition::HostScoped | ReuseDisposition::Unreusable => scope,
    }
}

/// Looks up a reusable intermediate node table and returns a cloned handle if present,
/// verifying host-table row equivalence for `HostScoped` nodes.
pub(crate) fn reuse_get<S>(
    memo: &NodeReuseMemo<S>,
    buffers: &FileBuffers<S>,
    node: PlanNodeId,
    deps: ReuseDeps,
    scope: WorkScope,
    hosted: &[HostedMemoTable<S::Table>],
) -> Option<S::Table>
where
    S: Tables,
{
    let disposition = deps.disposition();
    if memo.toggle == ReuseToggle::Disabled || disposition == ReuseDisposition::Unreusable {
        return None;
    }
    let key = ReuseKey {
        node,
        deps,
        scope: normalize_reuse_scope(deps, scope),
    };
    let bucket = memo.rows.get(&key)?;
    let expected_hosted: &[HostedMemoTable<S::Table>] =
        if disposition == ReuseDisposition::HostScoped {
            hosted
        } else {
            &[]
        };
    bucket
        .iter()
        .find(|entry| {
            hosted_tables_match(buffers, &entry.hosted, expected_hosted) == PopulationEquality::Same
        })
        .map(|entry| entry.table.clone())
}

/// Remembers small reusable intermediate node tables after a request finishes, up to 512 entries
/// and 128 cells per node table.
pub(crate) fn reuse_remember<S>(
    memo: &mut NodeReuseMemo<S>,
    buffers: &mut FileBuffers<S>,
    candidates: &[NodeReuseCandidate],
    scope: WorkScope,
    hosted: &[HostedMemoTable<S::Table>],
) where
    S: Tables,
{
    if memo.toggle == ReuseToggle::Disabled || usize::from(memo.entry_count) >= REUSE_ENTRY_LIMIT {
        return;
    }
    for &candidate in candidates {
        if usize::from(memo.entry_count) >= REUSE_ENTRY_LIMIT {
            break;
        }
        let disposition = candidate.deps.disposition();
        if disposition == ReuseDisposition::Unreusable {
            continue;
        }
        let ryo_operators::NodeTable::Materialized(table) =
            ryo_operators::run::service::table(buffers, candidate.node)
        else {
            continue;
        };
        let charge = {
            let reader = ryo_operators::run::service::read(buffers, &table);
            usize::from(cell_charge(reader.rows(), reader.width()))
        };
        if charge > REUSE_NODE_CELL_LIMIT {
            continue;
        }
        let key = ReuseKey {
            node: candidate.node,
            deps: candidate.deps,
            scope: normalize_reuse_scope(candidate.deps, scope),
        };
        let stored_hosted = if disposition == ReuseDisposition::HostScoped {
            hosted.to_vec()
        } else {
            Vec::new()
        };
        let bucket = memo.rows.entry(key).or_default();
        if bucket.iter().any(|existing| {
            hosted_tables_match(buffers, &existing.hosted, &stored_hosted)
                == PopulationEquality::Same
        }) {
            continue;
        }
        bucket.push(RememberedNode {
            hosted: stored_hosted,
            table,
        });
        memo.entry_count = Count::from(usize::from(memo.entry_count).saturating_add(1_usize));
    }
}
