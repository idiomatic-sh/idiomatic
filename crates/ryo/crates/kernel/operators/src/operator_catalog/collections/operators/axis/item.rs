//! Arguments of the axis operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::arguments::types::{Direction, ExistsMark};
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::types::NativeExtent;

/// `axis`: each start with the relatives the tree relation's direction reaches, kept to those of the
/// domain.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub struct AxisArguments {
    /// The starts.
    pub from: StepNumber,
    /// The tree relation walked.
    pub relation: StepNumber,
    /// Which way.
    pub direction: Direction,
    /// The relatives admitted.
    pub domain: StepNumber,
    /// Whether an existence check suffices for this traversal.
    pub exists: ExistsMark,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AxisArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.relation, arguments.domain])
}

use crate::operator_catalog::concepts::columns::service::append;
use crate::operator_catalog::constants::{AXIS_CHILD, AXIS_ID, AXIS_RELATED};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape, ShapeColumn};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &AxisArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [starts, _, _] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(append(
        starts,
        [ShapeColumn {
            name: String::from(<&str>::from(AXIS_RELATED)).into(),
            kind: CellKind::Node,
        }],
    ))
}

use crate::operator_catalog::concepts::columns::service::{borrowed_ordinal, row_numbers};
use rustc_hash::FxHashSet;
use ryo_relations::NodeId;
use ryo_table::{CellWord, ColumnNumber, ColumnRead as _, TableColumns, TableRead, TableWrite};
use std::ops::ControlFlow;
/// The physical hierarchy used by this traversal. Materialized edges may have multiple parents.
pub(crate) enum Links<'a, T, R> {
    /// Read parents and children from the compact file tree up to the admitted extent.
    Tree(&'a T, NodeId),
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
/// Borrow the admitted portion of the native hierarchy.
pub(crate) fn tree_links<T, R>(tree: &T, extent: NativeExtent) -> Links<'_, T, R>
where
    T: ryo_tree::TreeRead,
{
    let limit = match extent {
        NativeExtent::Own => u64::from(u32::from(tree.own_end())),
        NativeExtent::Whole => u64::try_from(usize::from(tree.element_count())).unwrap_or(u64::MAX),
        NativeExtent::Filled => 0,
    };
    Links::Tree(tree, NodeId::from(limit))
}
/// Keep just the supplied reader and its two column ordinals. The store owns both postings.
pub(crate) fn row_links<'t, T, R>(
    source: R,
    shape: &Shape,
) -> Result<Links<'t, T, R>, OperatorFault> {
    Ok(Links::Rows {
        source,
        parent: borrowed_ordinal(shape, <&str>::from(ryo_relations::PARENT).into())?,
        child: borrowed_ordinal(shape, AXIS_CHILD)?,
    })
}
/// Visit an adjacency list in original row order. A matched existential can stop before reading the tail.
fn neighbors<T, R>(
    links: &Links<'_, T, R>,
    node: NodeId,
    direction: Direction,
    mut visit: impl FnMut(NodeId) -> ControlFlow<()>,
) -> ControlFlow<()>
where
    T: ryo_tree::TreeRead,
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
        Links::Tree(tree, limit) => {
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
fn descendants<T, R>(links: &Links<'_, T, R>, node: NodeId, stack: &mut Vec<NodeId>)
where
    T: ryo_tree::TreeRead,
    R: TableRead,
{
    let before = stack.len();
    let _visited = neighbors(links, node, Direction::Child, |child| {
        stack.push(child);
        ControlFlow::Continue(())
    });
    stack.get_mut(before..).unwrap_or_default().reverse();
}
/// Walk parents breadth-first and emit the first admitted ancestor.
fn nearest<T, R>(
    links: &Links<'_, T, R>,
    start: NodeId,
    seen: &mut FxHashSet<NodeId>,
    allowed: impl Fn(NodeId) -> Option<NodeId>,
    mut emit: impl FnMut(NodeId),
) where
    T: ryo_tree::TreeRead,
    R: TableRead,
{
    let mut queue = std::collections::VecDeque::from([start]);
    while let Some(candidate) = queue.pop_front() {
        if neighbors(links, candidate, Direction::Parent, |neighbor| {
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
fn sibling<T, R>(
    links: &Links<'_, T, R>,
    start: NodeId,
    direction: Direction,
) -> Result<Option<NodeId>, OperatorFault>
where
    T: ryo_tree::TreeRead,
{
    let Links::Tree(tree, limit) = links else {
        return Err(OperatorFault::WrongBinding);
    };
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
pub(crate) fn run<T, R>(
    args: &AxisArguments,
    input: &impl TableColumns,
    shape: &Shape,
    domain: &impl TableRead,
    domain_shape: &Shape,
    links: &Links<'_, T, R>,
    writer: &mut impl TableWrite,
) -> Result<(), OperatorFault>
where
    R: TableRead,
    T: ryo_tree::TreeRead,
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
                if let Some(candidate) = sibling(links, start, args.direction)?
                    && allowed(candidate).is_some()
                {
                    emit(candidate);
                }
            }
            Direction::NearestAncestor => nearest(links, start, &mut seen, allowed, &mut emit),
            Direction::Deep => {
                // The authored traversal is tree preorder with the immediate children omitted.
                // Read child links: a token's stored ordinal does not encode its place in preorder.
                let Links::Tree(tree, _) = links else {
                    return Err(OperatorFault::WrongOperation);
                };
                let Ok(origin) = u32::try_from(u64::from(start)) else {
                    continue;
                };
                stack.clear();
                descendants(links, start, &mut stack);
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
                    descendants(links, candidate, &mut stack);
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
                    if neighbors(links, candidate, direction, visit).is_break() {
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

item!(Axis, AxisArguments);
