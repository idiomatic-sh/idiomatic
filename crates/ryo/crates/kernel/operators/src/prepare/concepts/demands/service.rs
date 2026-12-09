//! Gather physical demand from each rule's reachable inputs.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::schema::plan_index;
use crate::prepare::types::{
    BoundSource, ColumnSet, Demand, InputDemand, LogicalProgram, PlanNodeId, PreparedProgram,
    Producer, RuleFault,
};
use rustc_hash::FxHashMap;
use ryo_table::{ColumnNumber, table::service::columns};
/// Merge multiple physical projections of the same provider in first-demand order.
fn merge_columns(prior: &mut InputDemand, another: &InputDemand) {
    if let (Demand::Columns(before), Demand::Columns(after)) = (&mut prior.demand, &another.demand)
        && !after.0.iter().all(|column| before.0.contains(column))
    {
        let mut merged = std::mem::take(&mut before.0).into_vec();
        for &column in &after.0 {
            if !merged.contains(&column) {
                merged.push(column);
            }
        }
        before.0 = merged.into();
    }
}
/// Traverse demanded predecessors independently for each rule without allocating dense rule IDs.
pub(crate) fn collect_demands(
    graph: &mut PreparedProgram,
    logical: &LogicalProgram<'_>,
    admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
) -> Result<(), OperatorFault> {
    let graph = graph.as_mut();
    let mut visited = vec![None; graph.nodes.len()];
    let mut pending = Vec::new();
    let mut global = FxHashMap::default();
    for output in &logical.as_ref().emits {
        let rule = &output.rule;
        let node = &output.node;
        let root = graph
            .nodes
            .get(plan_index(*node).0)
            .ok_or(OperatorFault::MissingInput)?;
        if let Some(fault) = root.fault.as_ref().or_else(|| admission_faults.get(node)) {
            graph.refused.push(RuleFault {
                rule: *rule,
                fault: fault.clone(),
            });
            continue;
        }
        let wanted = graph.rule_demands.entry(*rule).or_default();
        pending.push(*node);
        while let Some(id) = pending.pop() {
            let index = plan_index(id).0;
            if visited
                .get_mut(index)
                .ok_or(OperatorFault::MissingInput)?
                .replace(*rule)
                == Some(*rule)
            {
                continue;
            }
            let bound = graph.nodes.get(index).ok_or(OperatorFault::MissingInput)?;
            for (ordinal, producer) in bound.producers.iter().enumerate() {
                match producer {
                    Producer::Node(prior) => pending.push(*prior),
                    Producer::Relation(relation) => {
                        let shape = bound
                            .source_shapes
                            .get(ordinal)
                            .ok_or(OperatorFault::MissingInput)?;
                        let physical = match bound
                            .sources
                            .get(ordinal)
                            .ok_or(OperatorFault::MissingInput)?
                        {
                            BoundSource::Tree { columns, .. } => columns.clone(),
                            BoundSource::Node(_)
                            | BoundSource::Catalog { .. }
                            | BoundSource::Other => (0..columns(shape).len())
                                .map(|offset| u32::try_from(offset).map(ColumnNumber::from))
                                .collect::<Result<_, _>>()
                                .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                        };
                        let demand = InputDemand {
                            input: *relation,
                            demand: Demand::Columns(ColumnSet(physical)),
                        };
                        if let Some(prior) =
                            wanted.iter_mut().find(|entry| entry.input == *relation)
                        {
                            merge_columns(prior, &demand);
                        } else {
                            wanted.push(demand.clone());
                        }
                        let slot = global
                            .entry(*relation)
                            .or_insert_with(|| graph.demands.len());
                        if let Some(prior) = graph.demands.get_mut(*slot) {
                            merge_columns(prior, &demand);
                        } else {
                            graph.demands.push(demand);
                        }
                    }
                    Producer::Frontier(_)
                    | Producer::Hosted(_)
                    | Producer::Supplied(_)
                    | Producer::Observation(_) => {}
                }
            }
        }
    }
    Ok(())
}
