//! Catalog and execution behavior for the subtree-class operator.
use crate::kernels::concepts::subtree_class_kernel::interface::SubtreeClassKernelServicePort;
use crate::kernels::concepts::subtree_signatures::interface::SubtreeSignaturesServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::interface::{
    PairIo, PairedColumnsServicePort,
};
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SubtreeClassArguments;
use hashbrown::HashTable;
use instrumentation::Instruments as _;
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use ryo_relations::cells::types::NodeId;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, RowNumber, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use std::collections::hash_map::Entry;
use std::hash::Hasher as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SubtreeClassArguments) -> StepInputs {
    StepInputs(vec![
        arguments.from,
        arguments.relation,
        arguments.labels,
        arguments.leaves,
    ])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SubtreeClassArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Number,
        }],
    )))
}

/// Labels and edges remain stored in their original columns until a reachable node needs them.
enum Member {
    /// No corresponding label row.
    Unknown,
    /// The first matching leaf row shadows a node label and all outgoing edges.
    Leaf(RowNumber),
    /// The first matching ordinary label and the ordered rows of the corresponding edges.
    Inner(RowNumber, Vec<RowNumber>),
}

/// The labels and sorted edge fields are read where the table stores them.
struct SignatureReader<'a, C> {
    /// Selected label columns in the leaf relation.
    leaf: &'a [C],
    /// Selected label columns in the node relation.
    node: &'a [C],
    /// Edge fields that establish the order and identity of a child.
    steps: &'a [C],
    /// Endpoint identifying the child at an edge row.
    child: C,
}
/// Hash of the full structural signature. Equal hashes still require comparing the input columns.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SignatureHash(u64);

/// The first occurrence of a complete structural class.
struct Representative<'a> {
    /// Complete signature hash for bucket relocation.
    hash: SignatureHash,
    /// First member with this signature, kept in its input tables.
    member: &'a Member,
    /// Class assigned in first encounter order.
    class: CellWord,
}

/// One suspended bottom-up classification frame borrows its remaining child ordinals.
enum Visit<'a> {
    /// Start or reuse the class of this node.
    Open(NodeId),
    /// Process remaining children in the original reverse-stack order.
    Children(NodeId, &'a [RowNumber]),
}

impl<C: ColumnRead> SubtreeSignaturesServicePort for SignatureReader<'_, C> {
    type Member = Member;
    type Representatives<'a> = HashTable<Representative<'a>>;
    /// Enumerate the original class signature lazily. Within each family the label and edge widths
    /// are fixed by the schema. A missing child class makes the entire signature incomplete.
    fn signature<'a>(
        &'a self,
        member: &'a Member,
        classes: &'a FxHashMap<NodeId, Option<CellWord>>,
    ) -> Option<impl Iterator<Item = Option<CellWord>> + Clone + 'a> {
        let (family, labels, at, children) = match member {
            Member::Inner(at, rows) => (0_u64, self.node, *at, rows.as_slice()),
            Member::Leaf(at) => (1_u64, self.leaf, *at, &[][..]),
            Member::Unknown => return None,
        };
        let label = labels.iter().map(move |cursor| Some(cursor.at(at)));
        let edges = children.iter().flat_map(move |&row| {
            let id = NodeId::from(u64::from(self.child.at(row)));
            self.steps
                .iter()
                .map(move |column| Some(column.at(row)))
                .chain(std::iter::once(classes.get(&id).copied().flatten()))
        });
        Some(
            std::iter::once(Some(family.into()))
                .chain(label)
                .chain(edges),
        )
    }

    /// Assign the first encountered class to an equivalent complete signature. A full-hash collision
    /// always compares both member signatures, including every edge field and child class.
    fn intern<'a>(
        &self,
        member: &'a Member,
        classes: &FxHashMap<NodeId, Option<CellWord>>,
        index: &mut HashTable<Representative<'a>>,
    ) -> Result<Option<CellWord>, OperatorFault> {
        let Some(words) = self.signature(member, classes) else {
            return Ok(None);
        };
        let mut hash = FxHasher::default();
        for word in words.clone() {
            let Some(word) = word else {
                return Ok(None);
            };
            hash.write_u64(u64::from(word));
        }
        let hash = SignatureHash(hash.finish());
        let next = u64::try_from(index.len())
            .map_err(|_overflow| OperatorFault::ShapeMismatch)?
            .into();
        let class = index
            .entry(
                hash.0,
                |known| {
                    known.hash == hash
                        && self
                            .signature(known.member, classes)
                            .is_some_and(|candidate| candidate.eq(words.clone()))
                },
                |known| known.hash.0,
            )
            .or_insert_with(|| Representative {
                hash,
                member,
                class: next,
            })
            .get()
            .class;
        Ok(Some(class))
    }

    /// Assign classes bottom-up. A class key contains every label and edge field, so an
    /// ordinary hash collision cannot identify different subtrees as equivalent.
    fn classify(
        &self,
        order: &[NodeId],
        members: &FxHashMap<NodeId, Member>,
    ) -> Result<FxHashMap<NodeId, Option<CellWord>>, OperatorFault> {
        let mut index = HashTable::new();
        let mut classes = FxHashMap::default();
        let mut visiting = FxHashSet::default();
        let mut stack = Vec::new();
        for &root in order {
            stack.push(Visit::Open(root));
            while let Some(frame) = stack.pop() {
                let node = match frame {
                    Visit::Open(node) | Visit::Children(node, _) => node,
                };
                if classes.contains_key(&node) {
                    continue;
                }
                let Some(member) = members.get(&node) else {
                    return Err(OperatorFault::MissingInput);
                };
                let children = match member {
                    Member::Inner(_, rows) => rows.as_slice(),
                    Member::Leaf(_) => &[],
                    Member::Unknown => {
                        let _previous = classes.insert(node, None);
                        continue;
                    }
                };
                match frame {
                    Visit::Open(_) => {
                        if !visiting.insert(node) {
                            let _previous = classes.insert(node, None);
                            continue;
                        }
                        stack.push(Visit::Children(node, children));
                        continue;
                    }
                    Visit::Children(_, remaining) => {
                        if let Some((&last, previous)) = remaining.split_last() {
                            stack.push(Visit::Children(node, previous));
                            let child = NodeId::from(u64::from(self.child.at(last)));
                            if !classes.contains_key(&child) {
                                stack.push(Visit::Open(child));
                            }
                            continue;
                        }
                    }
                }
                let _was_visiting = visiting.remove(&node);
                let class = self.intern(member, &classes, &mut index)?;
                let _previous = classes.insert(node, class);
            }
        }
        Ok(classes)
    }
}

item!(SubtreeClassItem, SubtreeClass, SubtreeClassArguments);

impl<'scan, Session> SubtreeClassKernelServicePort for Session
where
    Session: PairedColumnsServicePort<'scan, 2>,
    Session::Writer: TableWrite,
    Session::Left: TableRead,
    Session::Right: TableRead,
{
    type Arguments = SubtreeClassArguments;
    /// Classify the input rows by their ordered subtrees.
    fn write_subtree_class(
        &mut self,
        arguments: &SubtreeClassArguments,
        shapes: &[Shape],
    ) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let PairIo {
                    left: input,
                    right: edges,
                    related: [nodes, leaves],
                    writer: out,
                } = self.active_pair();
                let [source_shape, edges_shape, nodes_shape, leaves_shape, ..] = shapes else {
                    return Err(OperatorFault::MissingInput);
                };
                let id = input.column(ColumnNumber::from(DeclaredFieldIndex::try_from((
                    source_shape,
                    &arguments.id,
                ))?));
                let parent = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    edges_shape,
                    &arguments.parent,
                ))?);
                let child = edges.column(ColumnNumber::from(DeclaredFieldIndex::try_from((
                    edges_shape,
                    &arguments.child,
                ))?));
                let steps = edges.cursors(&Vec::from(DeclaredFieldIndices::try_from((
                    edges_shape,
                    arguments.step.as_slice(),
                ))?));
                let node_id =
                    ColumnNumber::from(DeclaredFieldIndex::try_from((nodes_shape, &arguments.id))?);
                let node_labels = nodes.cursors(&Vec::from(DeclaredFieldIndices::try_from((
                    nodes_shape,
                    arguments.label.as_slice(),
                ))?));
                let leaf_id = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    leaves_shape,
                    &arguments.id,
                ))?);
                let leaf_labels = leaves.cursors(&Vec::from(DeclaredFieldIndices::try_from((
                    leaves_shape,
                    arguments.leaf_label.as_slice(),
                ))?));
                let mut frontier = Vec::new();
                for at in RowNumbers::try_from(input.rows())? {
                    frontier.push(NodeId::from(u64::from(id.at(at))));
                }
                let mut members = FxHashMap::default();
                let mut order = Vec::new();
                let mut next = Vec::new();
                while !frontier.is_empty() {
                    frontier.sort_unstable();
                    frontier.dedup();
                    for root in frontier.drain(..) {
                        let Entry::Vacant(entry) = members.entry(root) else {
                            continue;
                        };
                        let member = if let Some(at) =
                            leaves.find(leaf_id, u64::from(root).into()).next()
                        {
                            Member::Leaf(at)
                        } else if let Some(at) = nodes.find(node_id, u64::from(root).into()).next()
                        {
                            let mut children = Vec::new();
                            edges.matching(parent, u64::from(root).into(), &mut children);
                            children.sort_unstable_by(|left, right| {
                                steps
                                    .iter()
                                    .map(|step| step.at(*left))
                                    .cmp(steps.iter().map(|step| step.at(*right)))
                                    .then_with(|| child.at(*left).cmp(&child.at(*right)))
                            });
                            for &row in &children {
                                next.push(NodeId::from(u64::from(child.at(row))));
                            }
                            Member::Inner(at, children)
                        } else {
                            Member::Unknown
                        };
                        let _root = entry.insert(member);
                        order.push(root);
                    }
                    std::mem::swap(&mut next, &mut frontier);
                }
                let reader = SignatureReader {
                    leaf: &leaf_labels,
                    node: &node_labels,
                    steps: &steps,
                    child,
                };
                let classes = reader.classify(&order, &members)?;

                let output_columns = input.all_columns()?;
                for at in RowNumbers::try_from(input.rows())? {
                    if let Some(Some(class)) = classes.get(&NodeId::from(u64::from(id.at(at)))) {
                        RowWriteServicePort::project_row(
                            out,
                            ProjectedRow::from((&output_columns, at, CellKind::Number, *class)),
                        );
                    }
                }
                Ok(())
            })
    }
}
