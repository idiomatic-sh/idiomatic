//! Hierarchy axis traversal over native syntax trees and materialized edge rows.
use crate::operator_catalog::collections::operators::axis::item::AxisArguments;
use crate::operator_catalog::concepts::arguments::types::{Direction, ExistsMark};
use crate::operator_catalog::concepts::columns::service::{borrowed_ordinal, row_numbers};
use crate::operator_catalog::constants::{AXIS_CHILD, AXIS_ID};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::types::{BoundNode, BoundSource, PreparedProgram, TreeForm};
use crate::run::interface::PlanInputs;
use crate::run::types::{NativeExtent, RunPhase};
use rustc_hash::FxHashSet;
use ryo_relations::NodeId;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Shape, TableColumns, TableRead, TableWrite,
    Tables,
};
use ryo_tree::TreeRead as _;
use std::ops::ControlFlow;

/// The physical hierarchy used by this traversal. Materialized edges may have multiple parents.
pub(crate) enum Links<'a, P, R> {
    /// Read parents and children from the compact file tree up to the admitted extent.
    Tree(&'a P, NodeId),
    /// Use the supplied edge rows when the worker does not own their tree.
    Rows {
        /// Key-to-row lookup and ordered columns live with the source table.
        source: R,
        /// Column holding the parent identity.
        parent: ColumnNumber,
        /// Column holding the child identity.
        child: ColumnNumber,
    },
}

/// Determine whether the axis edge input can read directly from the native tree or must read rows.
pub(crate) fn axis_extent<S, P>(
    program: &PreparedProgram,
    node: &BoundNode,
    inputs: &P,
) -> Result<NativeExtent, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let edge_input = match node.sources.get(1) {
        Some(BoundSource::Tree {
            form: TreeForm::Edges,
            ..
        }) => node.producers.get(1),
        Some(BoundSource::Node(id)) => {
            let parent = program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(*id).0)
                .ok_or(OperatorFault::NotRun)?;
            if matches!(
                (&parent.call, parent.sources.first()),
                (
                    Call::Base(_),
                    Some(BoundSource::Tree {
                        form: TreeForm::Edges,
                        ..
                    })
                )
            ) {
                parent.producers.first()
            } else {
                None
            }
        }
        _ => None,
    };
    Ok(match (inputs.phase(), edge_input) {
        (RunPhase::File(_), Some(crate::prepare::types::Producer::Relation(id))) => {
            inputs.native_extent(*id)
        }
        _ => NativeExtent::Filled,
    })
}

/// Borrow the admitted portion of the native hierarchy.
pub(crate) fn tree_links<S, P, R>(inputs: &P, extent: NativeExtent) -> Links<'_, P, R>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let tree = inputs.tree();
    let limit = match extent {
        NativeExtent::Own => u64::from(u32::from(tree.own_end())),
        NativeExtent::Whole => u64::try_from(usize::from(tree.element_count())).unwrap_or(u64::MAX),
        NativeExtent::Filled => 0,
    };
    Links::Tree(inputs, NodeId::from(limit))
}

/// Keep just the supplied reader and its two column ordinals. The store owns both postings.
pub(crate) fn row_links<'t, P, R>(
    source: R,
    shape: &Shape,
) -> Result<Links<'t, P, R>, OperatorFault> {
    Ok(Links::Rows {
        source,
        parent: borrowed_ordinal(shape, <&str>::from(ryo_relations::PARENT).into())?,
        child: borrowed_ordinal(shape, AXIS_CHILD)?,
    })
}

/// Visit an adjacency list in original row order. A matched existential can stop before reading the tail.
fn neighbors<S, P, R>(
    links: &Links<'_, P, R>,
    node: NodeId,
    direction: Direction,
    mut visit: impl FnMut(NodeId) -> ControlFlow<()>,
) -> ControlFlow<()>
where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    match links {
        Links::Rows {
            source,
            parent,
            child,
        } => {
            let (key, value) = if matches!(direction, Direction::Parent | Direction::Ancestor) {
                (*child, *parent)
            } else {
                (*parent, *child)
            };
            let endpoint = source.column(value);
            for &row in source.rows_of(key, u64::from(node).into()).0 {
                visit(NodeId::from(u64::from(endpoint.at(row))))?;
            }
        }
        Links::Tree(inputs, limit) => {
            let tree = inputs.tree();
            let Ok(position) = u32::try_from(u64::from(node)) else {
                return ControlFlow::Continue(());
            };
            if u64::from(position) < u64::from(*limit) {
                if matches!(direction, Direction::Parent | Direction::Ancestor) {
                    let parent = u32::from(tree.parent_of(position.into()));
                    if position != 0 && parent != position {
                        visit(NodeId::from(u64::from(parent)))?;
                    }
                } else {
                    for child in tree
                        .child_rows(position.into())
                        .map(u32::from)
                        .filter(|id| u64::from(*id) < u64::from(*limit))
                    {
                        visit(NodeId::from(u64::from(child)))?;
                    }
                }
            }
        }
    }
    ControlFlow::Continue(())
}

/// Push children in reverse order so the next pop descends into the first child.
fn descendants<S, P, R>(links: &Links<'_, P, R>, node: NodeId, stack: &mut Vec<NodeId>)
where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    let before = stack.len();
    let _visited = neighbors::<S, P, R>(links, node, Direction::Child, |child| {
        stack.push(child);
        ControlFlow::Continue(())
    });
    stack.get_mut(before..).unwrap_or_default().reverse();
}

/// Walk parents breadth-first and emit the first admitted ancestor.
fn nearest<S, P, R>(
    links: &Links<'_, P, R>,
    start: NodeId,
    seen: &mut FxHashSet<NodeId>,
    allowed: impl Fn(NodeId) -> Option<NodeId>,
    mut emit: impl FnMut(NodeId),
) where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    let mut queue = std::collections::VecDeque::from([start]);
    while let Some(candidate) = queue.pop_front() {
        if neighbors::<S, P, R>(links, candidate, Direction::Parent, |neighbor| {
            if seen.insert(neighbor) {
                if allowed(neighbor).is_some() {
                    emit(neighbor);
                    return ControlFlow::Break(());
                }
                queue.push_back(neighbor);
            }
            ControlFlow::Continue(())
        })
        .is_break()
        {
            break;
        }
    }
}

/// Siblings belong to the source tree's ordered child list.
fn sibling<S, P, R>(
    links: &Links<'_, P, R>,
    start: NodeId,
    direction: Direction,
) -> Result<Option<NodeId>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let Links::Tree(inputs, limit) = links else {
        return Err(OperatorFault::WrongBinding);
    };
    let tree = inputs.tree();
    let Ok(id) = u32::try_from(u64::from(start)) else {
        return Ok(None);
    };
    if id == 0 || u64::from(id) >= u64::from(*limit) {
        return Ok(None);
    }
    let parent = tree.parent_of(id.into());
    if u32::from(parent) == id {
        return Ok(None);
    }
    let children = tree.children_of(parent);
    let offset = if direction == Direction::NextSibling {
        1
    } else {
        -1
    };
    Ok(children
        .iter()
        .position(|at| u32::from(*at) == id)
        .and_then(|at| at.checked_add_signed(offset))
        .and_then(|at| children.get(at))
        .map(|at| u64::from(u32::from(*at)).into()))
}

/// Look up just the reached node in the domain's existing index.
fn admitted(domain: &impl TableRead, column: ColumnNumber, node: NodeId) -> Option<NodeId> {
    domain
        .rows_of(column, u64::from(node).into())
        .0
        .first()
        .map(|_| node)
}

/// Emit axis matches after applying the domain and existence policy.
pub(crate) fn axis_run<S, P, R>(
    args: &AxisArguments,
    input: &impl TableColumns,
    shape: &Shape,
    domain: &impl TableRead,
    domain_shape: &Shape,
    links: &Links<'_, P, R>,
    writer: &mut impl TableWrite,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    R: TableRead,
{
    let src = input.column(borrowed_ordinal(shape, AXIS_ID)?);
    let domain_id = borrowed_ordinal(domain_shape, AXIS_ID)?;
    if usize::from(domain.rows()) == 0 {
        return Ok(());
    }
    let output_columns = crate::operator_catalog::concepts::columns::service::all_columns(input)?;
    let allowed = |node: NodeId| admitted(domain, domain_id, node);
    let mut seen = FxHashSet::default();
    let mut stack = Vec::new();
    for row_number in row_numbers(input.rows())? {
        let start = NodeId::from(u64::from(src.at(row_number)));
        let mut emit = |candidate: NodeId| {
            crate::operator_catalog::concepts::columns::service::with_field(
                writer,
                input,
                &output_columns,
                row_number,
                CellKind::Node,
                CellWord::from(u64::from(candidate)),
            );
        };
        seen.clear();
        stack.clear();
        stack.push(start);
        match args.direction {
            Direction::NextSibling | Direction::PreviousSibling => {
                if let Some(candidate) = sibling::<S, P, R>(links, start, args.direction)?
                    && allowed(candidate).is_some()
                {
                    emit(candidate);
                }
            }
            Direction::NearestAncestor => {
                nearest::<S, P, R>(links, start, &mut seen, allowed, &mut emit);
            }
            Direction::Deep => {
                let Links::Tree(inputs, _) = links else {
                    return Err(OperatorFault::WrongOperation);
                };
                let tree = inputs.tree();
                let Ok(origin) = u32::try_from(u64::from(start)) else {
                    continue;
                };
                stack.clear();
                descendants::<S, P, R>(links, start, &mut stack);
                while let Some(candidate) = stack.pop() {
                    let position = u32::try_from(u64::from(candidate))
                        .map_err(|_overflow| OperatorFault::WrongBinding)?;
                    if u32::from(tree.parent_of(position.into())) != origin
                        && allowed(candidate).is_some()
                    {
                        emit(candidate);
                        if args.exists == ExistsMark::Marked {
                            break;
                        }
                    }
                    descendants::<S, P, R>(links, candidate, &mut stack);
                }
            }
            direction @ (Direction::Parent
            | Direction::Child
            | Direction::Ancestor
            | Direction::Descendant) => {
                let transitive = matches!(direction, Direction::Ancestor | Direction::Descendant);
                while let Some(candidate) = stack.pop() {
                    let visit = |neighbor| {
                        if !seen.insert(neighbor) {
                            return ControlFlow::Continue(());
                        }
                        if let Some(reached) = allowed(neighbor) {
                            emit(reached);
                            if args.exists == ExistsMark::Marked {
                                return ControlFlow::Break(());
                            }
                        }
                        if transitive {
                            stack.push(neighbor);
                        }
                        ControlFlow::Continue(())
                    };
                    if neighbors::<S, P, R>(links, candidate, direction, visit).is_break() {
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Execute an axis kernel over a materialized edge relation reader.
pub(crate) fn run_filled<S, P>(
    args: &AxisArguments,
    shapes: &[Shape],
    source: &S::Reader<'_>,
    domain: &S::Reader<'_>,
    edge_rows: S::Reader<'_>,
    out: &mut S::Writer,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let s0 = shapes.first().ok_or(OperatorFault::MissingInput)?;
    let s1 = shapes.get(1).ok_or(OperatorFault::MissingInput)?;
    let s2 = shapes.get(2).ok_or(OperatorFault::MissingInput)?;
    let links = row_links::<P, _>(edge_rows, s1)?;
    axis_run::<S, P, _>(args, source, s0, domain, s2, &links, out)
}

/// Execute an axis kernel over the native syntax tree extent.
pub(crate) fn run_tree<S, P>(
    args: &AxisArguments,
    shapes: &[Shape],
    source: &S::Reader<'_>,
    domain: &S::Reader<'_>,
    inputs: &P,
    extent: NativeExtent,
    out: &mut S::Writer,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let s0 = shapes.first().ok_or(OperatorFault::MissingInput)?;
    let s2 = shapes.get(2).ok_or(OperatorFault::MissingInput)?;
    let links = tree_links::<S, P, S::Reader<'_>>(inputs, extent);
    axis_run::<S, P, _>(args, source, s0, domain, s2, &links, out)
}
