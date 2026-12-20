//! Cell-budget accounting, `EvaluatedMemo` lookup/admission via `same_rows`, and `NodeReuseMemo`
//! seeding via `FileBuffers::seed`.
use super::interface::{RepeatMemoServicePort, RepeatsServicePort};
use super::types::MemoMiss;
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
use crate::cross_file::schema::CrossFileCount;
use std::fmt::{Debug, Formatter, Result as FmtResult};

use crate::scan::types::BindingPlace;

use super::types::ReusableNodes;
use crate::cross_file::concepts::framing::types::CarriedNodeSet;
use core::ops::BitOr;
use core::ops::Deref;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::NodeTable;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort;
use ryo_programs::load::types::ProgramBasesView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::schema::FilesystemFile;
use ryo_relations::cells::interface::RelationsItem as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{Count, PopulationEquality, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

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
}
impl BitOr for ReuseDeps {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
impl From<ReuseDeps> for ReuseDisposition {
    fn from(deps: ReuseDeps) -> Self {
        if deps.0 & (ReuseDeps::VARIABLE.0 | ReuseDeps::RESTORED.0) != 0 {
            Self::Unreusable
        } else if deps == ReuseDeps::NONE {
            Self::Constant
        } else if deps.0 & ReuseDeps::HOST.0 == 0 {
            Self::InventoryOnly
        } else {
            Self::HostScoped
        }
    }
}
impl<S> From<Count> for NodeReuseMemo<S>
where
    S: Tables,
{
    /// Creates a new reuse memo, enabled only when `request_count > 1`.
    fn from(request_count: Count) -> Self {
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
pub(super) struct RepeatsService<Cat, I> {
    /// Shared relation catalog metadata.
    catalog: Cat,
    /// Production measurement adapter.
    instruments: I,
}

impl<Cat, I> RepeatsService<Cat, I>
where
    Cat: Deref<Target: Catalog>,
    I: Instruments,
{
    /// Constructs a repeats analysis service owning `catalog`.
    pub(super) const fn new(catalog: Cat, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }
}

/// Borrowed repeat-memo reader pairing a [`RepeatsService`] owner with a worker frame.
pub(super) struct RepeatsReader<'a, P, W> {
    /// Owning repeats policy.
    owner: &'a P,
    /// Active worker frame for the current group.
    worker: &'a W,
}

impl<'a, P, W> RepeatsReader<'a, P, W> {
    /// Binds an owning repeats policy and worker frame for evaluation memo lookups.
    pub(super) const fn with(owner: &'a P, worker: &'a W) -> Self {
        Self { owner, worker }
    }
}

/// Computes the cell charge for one stored table: `rows.saturating_mul(width.max(1))`,
/// ensuring zero-width or file-only tables still charge at least one cell per row.
#[must_use = "Sum cell_charge across all input populations and project tables."]
fn cell_charge(rows: RowCount, width: Count) -> Count {
    Count::from(usize::from(rows).saturating_mul(usize::from(width).max(1_usize)))
}

/// Normalizes a [`WorkScope`] according to a node's dependency bits.
fn normalize_reuse_scope(deps: ReuseDeps, mut scope: WorkScope) -> WorkScope {
    match ReuseDisposition::from(deps) {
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

impl<Cat, I> RepeatsServicePort for RepeatsService<Cat, I>
where
    Cat: Deref<Target: Catalog> + Send + Sync,
    I: Instruments,
{
    type Session<'a, S, W>
        = RepeatsReader<'a, Self, W>
    where
        Self: 'a,
        S: Tables,
        W: WorkerFrameServicePort<S> + AsRef<S> + 'a;
    fn cell_charge(&self, rows: RowCount, width: Count) -> Count {
        cell_charge(rows, width)
    }
    fn compute_reusable_nodes(
        &self,
        programs: &Programs,
        rule: RuleOrdinal,
        plan: &PreparedProgram,
        root: PlanNodeId,
        carried_nodes: &CarriedNodeSet,
    ) -> ReusableNodes {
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
            if carried_nodes.0.contains(&node) {
                continue;
            }
            for &src in PreparedNode::from((plan, node)).inputs {
                if !visited.contains(&src) {
                    stack.push((src, false));
                }
            }
        }

        let fs_file_name: &str = self.catalog.name(FilesystemFile::RELATION).into();
        let Ok(bases) = ProgramBasesView::from((programs, rule)).0 else {
            return ReusableNodes::default();
        };
        let mut base_by_node: FxHashMap<PlanNodeId, &str> = FxHashMap::default();
        for base in bases {
            let _prev = base_by_node.insert(base.node, base.name.as_ref());
        }

        let mut masks: FxHashMap<PlanNodeId, ReuseDeps> = FxHashMap::default();
        let mut reusable = Vec::new();
        for node in demanded {
            let node_inputs = PreparedNode::from((plan, node)).inputs;
            let mask = if carried_nodes.0.contains(&node) {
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
                    combined = combined | masks.get(&src).copied().unwrap_or(ReuseDeps::VARIABLE);
                }
                combined
            };
            let _prev = masks.insert(node, mask);
            if node != root && ReuseDisposition::from(mask) != ReuseDisposition::Unreusable {
                reusable.push(NodeReuseCandidate { node, deps: mask });
            }
        }
        ReusableNodes(reusable)
    }
}

impl<'a, P, W> From<(&'a P, &'a W)> for RepeatsReader<'a, P, W> {
    fn from((owner, worker): (&'a P, &'a W)) -> Self {
        Self::with(owner, worker)
    }
}
impl<Cat, I, S, W> RepeatMemoServicePort<S> for RepeatsReader<'_, RepeatsService<Cat, I>, W>
where
    Cat: Deref<Target: Catalog> + Send + Sync,
    I: Instruments,
    S: Tables,
    W: WorkerFrameServicePort<S> + AsRef<S>,
{
    fn admit_evaluation(
        &self,
        memo: &mut EvaluatedMemo<S>,

        candidate: &MemoCandidate<'_, S>,
    ) -> MemoAdmission {
        let start = self
            .owner
            .instruments
            .enter(concat!(module_path!(), stringify!(::admit_evaluation)).into());
        let admission = (|| {
            if usize::from(candidate.answer_rows) > ANSWER_ROW_LIMIT {
                return MemoAdmission::Rejected;
            }
            let mut total = 0_usize;
            for entry in candidate.inputs {
                let reader = self.worker.as_ref().read(&entry.table);
                total = total.saturating_add(usize::from(
                    self.owner.cell_charge(reader.rows(), reader.width()),
                ));
            }
            for entry in candidate.project {
                let reader = self.worker.as_ref().read(&entry.table);
                total = total.saturating_add(usize::from(
                    self.owner.cell_charge(reader.rows(), reader.width()),
                ));
            }
            for entry in candidate.hosted {
                let reader = self.worker.as_ref().read(&entry.table);
                total = total.saturating_add(usize::from(
                    self.owner.cell_charge(reader.rows(), reader.width()),
                ));
            }
            let charge = total.max(1_usize);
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
        })();
        self.owner.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::from(admission == MemoAdmission::Admitted)),
            }],
        );
        admission
    }

    fn find_evaluated(
        &self,
        memo: &mut EvaluatedMemo<S>,

        scope: WorkScope,
        inputs: &[CarriedMemoTable<S::Table>],
        project: &[ProjectMemoTable<S::Table>],
        hosted: &[HostedMemoTable<S::Table>],
    ) -> Result<S::Table, MemoMiss> {
        let bucket = memo.entries.get(&scope).ok_or(MemoMiss::UnknownScope)?;
        for entry in bucket {
            if entry.inputs.len() != inputs.len()
                || entry.project.len() != project.len()
                || RepeatMemoServicePort::hosted_tables_match(self, &entry.hosted, hosted)
                    != PopulationEquality::Same
            {
                continue;
            }
            let inputs_match = entry.inputs.iter().zip(inputs.iter()).all(|(left, right)| {
                left.input == right.input
                    && self.worker.as_ref().same_rows(&left.table, &right.table)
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
                        && self.worker.as_ref().same_rows(&left.table, &right.table)
                            == PopulationEquality::Same
                });
            if project_match {
                memo.hits = Count::from(usize::from(memo.hits).saturating_add(1_usize));
                return Ok(entry.output.clone());
            }
        }
        Err(MemoMiss::DifferentInputs)
    }
    fn reuse_get(
        &self,
        memo: &NodeReuseMemo<S>,

        node: PlanNodeId,
        deps: ReuseDeps,
        scope: WorkScope,
        hosted: &[HostedMemoTable<S::Table>],
    ) -> Result<S::Table, MemoMiss> {
        let disposition = ReuseDisposition::from(deps);
        if memo.toggle == ReuseToggle::Disabled || disposition == ReuseDisposition::Unreusable {
            return Err(MemoMiss::Ineligible);
        }
        let key = ReuseKey {
            node,
            deps,
            scope: normalize_reuse_scope(deps, scope),
        };
        let bucket = memo.rows.get(&key).ok_or(MemoMiss::UnknownScope)?;
        let expected_hosted: &[HostedMemoTable<S::Table>] =
            if disposition == ReuseDisposition::HostScoped {
                hosted
            } else {
                &[]
            };
        bucket
            .iter()
            .find(|entry| {
                RepeatMemoServicePort::hosted_tables_match(self, &entry.hosted, expected_hosted)
                    == PopulationEquality::Same
            })
            .map(|entry| entry.table.clone())
            .ok_or(MemoMiss::DifferentInputs)
    }
    fn reuse_remember(
        &self,
        memo: &mut NodeReuseMemo<S>,

        candidates: &[NodeReuseCandidate],
        scope: WorkScope,
        hosted: &[HostedMemoTable<S::Table>],
    ) {
        if memo.toggle == ReuseToggle::Disabled
            || usize::from(memo.entry_count) >= REUSE_ENTRY_LIMIT
        {
            return;
        }
        for &candidate in candidates {
            if usize::from(memo.entry_count) >= REUSE_ENTRY_LIMIT {
                break;
            }
            let disposition = ReuseDisposition::from(candidate.deps);
            if disposition == ReuseDisposition::Unreusable {
                continue;
            }
            let NodeTable::Materialized(table) = self.worker.table(candidate.node) else {
                continue;
            };
            let charge = {
                let reader = self.worker.as_ref().read(&table);
                usize::from(self.owner.cell_charge(reader.rows(), reader.width()))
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
                RepeatMemoServicePort::hosted_tables_match(self, &existing.hosted, &stored_hosted)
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
    fn hosted_tables_match(
        &self,

        left: &[HostedMemoTable<S::Table>],
        right: &[HostedMemoTable<S::Table>],
    ) -> PopulationEquality {
        if left.len() == right.len()
            && left.iter().zip(right.iter()).all(|(lhs, rhs)| {
                lhs.number == rhs.number
                    && self.worker.as_ref().same_rows(&lhs.table, &rhs.table)
                        == PopulationEquality::Same
            })
        {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }
}
impl<S> Default for EvaluatedMemo<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            entries: FxHashMap::default(),
            cells: Count::from(0_usize),
            hits: Count::from(0_usize),
        }
    }
}

impl<S: Tables> Debug for EvaluatedMemo<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(EvaluatedMemo))
            .field(stringify!(cells), &self.cells)
            .finish_non_exhaustive()
    }
}

impl<S: Tables> Debug for NodeReuseMemo<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(NodeReuseMemo))
            .field(stringify!(entry_count), &self.entry_count)
            .finish_non_exhaustive()
    }
}
