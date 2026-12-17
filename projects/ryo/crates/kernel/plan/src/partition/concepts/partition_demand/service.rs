//! Crossing demand proofs: join domains, walk domains, ancestor domains, and reach bounds.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::PartitionDemandServicePort;
use crate::expansion::types::Readers;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;

use crate::partition::concepts::columns::types::{EqualityPair, Locality, StepReach};
use crate::partition::concepts::origin::interface::OriginServicePort;

use crate::partition::concepts::origin::types::AxisOrientation;
use crate::partition::concepts::partition_demand::types::{DemandTotality, KeyedDemand};
use crate::partition::constants::ID_COLUMN;
use crate::partition::types::NodeDemand;
use instrumentation::Instruments;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Infer how a crossing can restrict the set of requested nodes.
#[derive(Debug)]
pub(super) struct PartitionDemandService<I, Origins, ColumnsOps> {
    /// Selected columns operations.
    columns: ColumnsOps,

    /// Trace a proof to its file-local source.
    origins: Origins,
    /// Shared with the rule cut owner.
    instruments: I,
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments, Origins: OriginServicePort>
    PartitionDemandService<I, Origins, ColumnsOps>
{
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(columns: ColumnsOps, instruments: I, origins: Origins) -> Self {
        Self {
            columns,
            origins,
            instruments,
        }
    }

    /// Prove one 2-way total cross-file select reader's keyed node demand on `source`.
    fn join_reader_demand(
        &self,
        steps: &Steps,
        local: &[Locality],
        source: StepNumber,
        reader: StepNumber,
    ) -> Option<KeyedDemand> {
        let OperatorCall::Select(select) = steps[..].get(usize::from(reader))? else {
            return None;
        };
        let [first_src, second_src] = select.sources.as_slice() else {
            return None;
        };
        if first_src.step == second_src.step || select_is_total(select) != DemandTotality::Total {
            return None;
        }
        let (side_count, other_step) = if second_src.step == source {
            (Count::from(1_usize), first_src.step)
        } else {
            (Count::from(0_usize), second_src.step)
        };
        let terms = self.columns.flattened_condition(&select.condition);
        terms.iter().find_map(|term| {
            let EqualityPair { left, right } =
                self.columns.equality_columns(steps, select, term).ok()?;
            if left.kind != CellKind::Node
                || right.kind != CellKind::Node
                || left.source == right.source
            {
                return None;
            }
            let (col, driver_col) = if left.source == side_count {
                (left.column, right.column)
            } else {
                (right.column, left.column)
            };
            let nodes = self
                .origins
                .node_origin(steps, local, other_step, driver_col)?;
            Some(KeyedDemand { column: col, nodes })
        })
    }
    /// Prove one cross-file hierarchy axis reader's keyed node demand on a native `(parent, child)` table.
    fn axis_reader_demand(
        &self,
        steps: &Steps,
        local: &[Locality],
        source: StepNumber,
        reader: StepNumber,
        extent: NodeExtent,
    ) -> Option<KeyedDemand> {
        let OperatorCall::Axis(axis) = steps[..].get(usize::from(reader))? else {
            return None;
        };
        if axis.relation != source || axis.from == source || axis.domain == source {
            return None;
        }
        let id_col = self
            .columns
            .find_column_index(&steps[axis.from], ID_COLUMN)
            .ok()?;
        let start = self.origins.node_origin(steps, local, axis.from, id_col)?;
        let (column, nodes) = match axis.direction {
            Direction::Child => (ColumnNumber::from(0_u32), start),
            Direction::Descendant => (
                ColumnNumber::from(0_u32),
                self.origins.union_demands(vec![
                    start.clone(),
                    NodeDemand::Below(Box::new(start), extent),
                ]),
            ),
            Direction::Parent => (ColumnNumber::from(1_u32), start),
            Direction::Ancestor | Direction::NearestAncestor => (
                ColumnNumber::from(1_u32),
                self.origins.union_demands(vec![
                    start.clone(),
                    NodeDemand::Above(Box::new(start), extent),
                ]),
            ),
            Direction::Deep | Direction::PreviousSibling | Direction::NextSibling => return None,
        };
        Some(KeyedDemand { column, nodes })
    }
    /// Prove one cross-file axis reader's reach demand on `source`.
    fn reach_reader_demand(
        &self,
        steps: &Steps,
        local: &[Locality],
        source: StepNumber,
        reader: StepNumber,
    ) -> Option<NodeDemand> {
        let OperatorCall::Axis(axis) = steps[..].get(usize::from(reader))? else {
            return None;
        };
        let count_in_axis = usize::from(axis.from == source)
            + usize::from(axis.domain == source)
            + usize::from(axis.relation == source);
        if count_in_axis != 1 {
            return None;
        }
        let orientation = self.origins.axis_orientation(axis.direction).ok()?;
        let extent = self
            .origins
            .native_child_extent(steps, axis.relation)
            .ok()?;
        if axis.from != source && axis.domain != source {
            return None;
        }
        let is_start = axis.from == source;
        let other = if is_start { axis.domain } else { axis.from };
        let id_col = self
            .columns
            .find_column_index(&steps[other], ID_COLUMN)
            .ok()?;
        let base = self.origins.node_origin(steps, local, other, id_col)?;
        Some(match (is_start, orientation) {
            (true, AxisOrientation::Ancestor) | (false, AxisOrientation::Descendant) => {
                NodeDemand::Below(Box::new(base), extent)
            }
            (true, AxisOrientation::Descendant) | (false, AxisOrientation::Ancestor) => {
                NodeDemand::Above(Box::new(base), extent)
            }
        })
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments, Origins: OriginServicePort>
    PartitionDemandServicePort for PartitionDemandService<I, Origins, ColumnsOps>
{
    fn collect_ancestor_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, StepNumber> {
        self.collect_ancestor_domains(steps, rule, local, reached, inputs)
    }

    /// Prove keyed node domains for crossing inputs read by cross-file selects and/or native hierarchy axes.
    fn collect_keyed_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, KeyedDemand> {
        let point = concat!(module_path!(), stringify!(::collect_keyed_domains)).into();
        self.instruments.measure(point, || {
            let mut found = BTreeMap::new();
            for &source in inputs {
                if matches!(&steps[rule], RuleEmit::Written(written) if written.step == source) {
                    continue;
                }
                let extent = self.origins.native_child_extent(steps, source).ok();
                let mut binding: Option<ColumnNumber> = None;
                let mut parts = Vec::new();
                let bounded = steps[Readers(source)]
                    .iter()
                    .copied()
                    .filter(|&reader| {
                        self.columns.reach_at(reached, reader) == StepReach::Reached
                            && self.columns.locality_at(local, reader) != Locality::Local
                    })
                    .all(|reader| {
                        let demand = self
                            .join_reader_demand(steps, local, source, reader)
                            .or_else(|| {
                                let ext = extent?;
                                self.axis_reader_demand(steps, local, source, reader, ext)
                            });
                        let Some(demand) = demand else {
                            return false;
                        };
                        parts.push(demand.nodes);
                        *binding.get_or_insert(demand.column) == demand.column
                    });
                if bounded && let Some(column) = binding {
                    drop(found.insert(
                        source,
                        KeyedDemand {
                            column,
                            nodes: self.origins.union_demands(parts),
                        },
                    ));
                }
            }
            found
        })
    }
    /// Prove `Reachable` node bounds for sources read only as `from` or `domain` of native hierarchy axes.
    fn collect_reach_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, NodeDemand> {
        let mut found = BTreeMap::new();
        for &source in inputs {
            if matches!(&steps[rule], RuleEmit::Written(written) if written.step == source) {
                continue;
            }
            let mut parts = Vec::new();
            let bounded = steps[Readers(source)]
                .iter()
                .copied()
                .filter(|&reader| {
                    self.columns.reach_at(reached, reader) == StepReach::Reached
                        && self.columns.locality_at(local, reader) != Locality::Local
                })
                .all(|reader| {
                    let Some(demand) = self.reach_reader_demand(steps, local, source, reader)
                    else {
                        return false;
                    };
                    parts.push(demand);
                    true
                });
            if bounded && !parts.is_empty() {
                drop(found.insert(source, self.origins.union_demands(parts)));
            }
        }
        found
    }
}

/// Report whether all condition and projection expressions of `select` are total (cannot fail on rows).
fn select_is_total(select: &SelectArguments) -> DemandTotality {
    let cond_ok = match &select.condition {
        RowCondition::Every => true,
        RowCondition::Tested(cond) => expr_is_total(cond.as_ref()) == DemandTotality::Total,
    };
    let items_ok = match &select.columns {
        SelectedColumns::All => true,
        SelectedColumns::Items(shared) => shared
            .as_ref()
            .iter()
            .all(|item| expr_is_total(&item.value) == DemandTotality::Total),
    };
    if cond_ok && items_ok {
        DemandTotality::Total
    } else {
        DemandTotality::Partial
    }
}

/// Report whether a scalar expression cannot fail dynamically on a row.
fn expr_is_total(expr: &PlanExpression) -> DemandTotality {
    let total = match expr {
        PlanExpression::Call(call) => {
            let arity = match call.function {
                Function::Lower => call.arguments.len() == 1,
                Function::StartsWith | Function::EndsWith | Function::FloatTextGreaterOrEqual => {
                    call.arguments.len() == 2
                }
                Function::Concat => true,
                Function::Matches | Function::GlobAny => {
                    call.arguments.len() == 2
                        && matches!(
                            call.arguments.get(1),
                            Some(PlanExpression::Literal(PlanConstant::Text(_)))
                        )
                }
                Function::Camel
                | Function::IntegerSuccessor
                | Function::Kebab
                | Function::NaturalLess
                | Function::NumericGreaterOrEqual
                | Function::Pascal
                | Function::Snake => false,
            };
            arity
                && call
                    .arguments
                    .iter()
                    .all(|arg| expr_is_total(arg) == DemandTotality::Total)
        }
        PlanExpression::And(pair)
        | PlanExpression::Or(pair)
        | PlanExpression::In(pair)
        | PlanExpression::NotIn(pair) => {
            expr_is_total(&pair.left) == DemandTotality::Total
                && expr_is_total(&pair.right) == DemandTotality::Total
        }
        PlanExpression::Compare(cmp) => {
            expr_is_total(&cmp.left) == DemandTotality::Total
                && expr_is_total(&cmp.right) == DemandTotality::Total
        }
        PlanExpression::Not(inner) => expr_is_total(inner) == DemandTotality::Total,
        PlanExpression::List(items) => items
            .iter()
            .all(|item| expr_is_total(item) == DemandTotality::Total),
        PlanExpression::Column(_) | PlanExpression::Literal(_) | PlanExpression::Number(_) => true,
    };
    if total {
        DemandTotality::Total
    } else {
        DemandTotality::Partial
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments, Origins: OriginServicePort>
    PartitionDemandService<I, Origins, ColumnsOps>
{
    /// Prove `BelowAncestorDomain` for native child edges read only by ancestor axes sharing one local domain.
    fn collect_ancestor_domains(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        reached: &[StepReach],
        inputs: &BTreeSet<StepNumber>,
    ) -> BTreeMap<StepNumber, StepNumber> {
        let mut domains = BTreeMap::new();
        for &source in inputs {
            if self
                .origins
                .native_child_extent(steps, source)
                .ok()
                .is_none()
                || matches!(&steps[rule], RuleEmit::Written(written) if written.step == source)
            {
                continue;
            }
            let mut common: Option<StepNumber> = None;
            let bounded = steps[Readers(source)]
                .iter()
                .copied()
                .filter(|&reader| {
                    self.columns.reach_at(reached, reader) == StepReach::Reached
                        && self.columns.locality_at(local, reader) != Locality::Local
                })
                .all(|reader| {
                    let Some(OperatorCall::Axis(axis)) = steps[..].get(usize::from(reader)) else {
                        return false;
                    };
                    if axis.direction != Direction::Ancestor
                        || axis.relation != source
                        || axis.from == source
                        || axis.domain == source
                    {
                        return false;
                    }
                    self.columns.locality_at(local, axis.domain) == Locality::Local
                        && self
                            .columns
                            .find_column_kind(&steps[axis.domain], ID_COLUMN)
                            .ok()
                            == Some(CellKind::Node)
                        && *common.get_or_insert(axis.domain) == axis.domain
                });
            if bounded && let Some(domain) = common {
                let _prev = domains.insert(source, domain);
            }
        }
        domains
    }
}
