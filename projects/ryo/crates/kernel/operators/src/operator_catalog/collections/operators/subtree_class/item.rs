//! Catalog and execution behavior for the subtree-class operator.
use crate::kernels::concepts::subtree_class_kernel::interface::SubtreeClassKernelServicePort;
use crate::kernels::concepts::subtree_signatures::interface::{
    SignatureFields, SubtreeSignaturesServicePort,
};
use crate::kernels::concepts::subtree_signatures::types::{
    NodeClasses, SignatureStream, SubtreeMembers, SubtreeNodeClass,
};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SubtreeClassArguments;
use hashbrown::HashTable;
use instrumentation::Instruments as _;
use rustc_hash::FxHashMap;
use rustc_hash::{FxHashSet, FxHasher};
use ryo_relations::cells::types::NodeId;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowBuffer;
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
pub(crate) enum Member {
    /// No corresponding label row.
    Unknown,
    /// The first matching leaf row shadows a node label and all outgoing edges.
    Leaf(RowNumber),
    /// The first matching ordinary label and the ordered rows of the corresponding edges.
    Inner(RowNumber, Vec<RowNumber>),
}

/// Hash of the full structural signature. Equal hashes still require comparing the input columns.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SignatureHash(u64);

/// The first occurrence of a complete structural class.
pub(crate) struct Representative<'a> {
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

// The worker already opened the child cursor. Read every descendant through that same
// cursor while the remaining projected fields stay borrowed from this paired scan.
impl<C: ColumnRead> SubtreeSignaturesServicePort for C {
    type Member = Member;
    type Representatives<'a> = HashTable<Representative<'a>>;
    /// Enumerate the original class signature lazily. Within each family the label and edge widths
    /// are fixed by the schema. A missing child class makes the entire signature incomplete.
    fn signature<'a>(
        &'a self,
        fields: &'a SignatureFields<'_, Self>,
        member: &'a Member,
        classes: &'a NodeClasses,
    ) -> SignatureStream<impl Iterator<Item = SubtreeNodeClass> + Clone + 'a> {
        let (family, labels, at, children) = match member {
            Member::Inner(at, rows) => (0_u64, fields.node, *at, rows.as_slice()),
            Member::Leaf(at) => (1_u64, fields.leaf, *at, &[][..]),
            Member::Unknown => return SignatureStream::Incomplete,
        };
        let label = labels
            .iter()
            .map(move |cursor| SubtreeNodeClass::Assigned(cursor.at(at)));
        let edges = children.iter().flat_map(move |&row| {
            let id = NodeId::from(u64::from(self.at(row)));
            fields
                .steps
                .iter()
                .map(move |column| SubtreeNodeClass::Assigned(column.at(row)))
                .chain(std::iter::once(
                    classes
                        .0
                        .get(&id)
                        .copied()
                        .unwrap_or(SubtreeNodeClass::Unresolved),
                ))
        });
        SignatureStream::Ready(
            std::iter::once(SubtreeNodeClass::Assigned(family.into()))
                .chain(label)
                .chain(edges),
        )
    }

    /// Assign the first encountered class to an equivalent complete signature. A full-hash collision
    /// always compares both member signatures, including every edge field and child class.
    fn intern<'a>(
        &self,
        fields: &SignatureFields<'_, Self>,
        member: &'a Member,
        classes: &NodeClasses,
        index: &mut HashTable<Representative<'a>>,
    ) -> Result<SubtreeNodeClass, OperatorFault> {
        let SignatureStream::Ready(words) = self.signature(fields, member, classes) else {
            return Ok(SubtreeNodeClass::Unresolved);
        };
        let mut hash = FxHasher::default();
        for word in words.clone() {
            let SubtreeNodeClass::Assigned(word) = word else {
                return Ok(SubtreeNodeClass::Unresolved);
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
                        && match self.signature(fields, known.member, classes) {
                            SignatureStream::Ready(candidate) => candidate.eq(words.clone()),
                            SignatureStream::Incomplete => false,
                        }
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
        Ok(SubtreeNodeClass::Assigned(class))
    }

    /// Assign classes bottom-up. A class key contains every label and edge field, so an
    /// ordinary hash collision cannot identify different subtrees as equivalent.
    fn classify(
        &self,
        fields: &SignatureFields<'_, Self>,
        order: &[NodeId],
        members: &SubtreeMembers<Member>,
    ) -> Result<NodeClasses, OperatorFault> {
        let mut index = HashTable::new();
        let mut classes = NodeClasses::default();
        let mut visiting = FxHashSet::default();
        let mut stack = Vec::new();
        for &root in order {
            stack.push(Visit::Open(root));
            while let Some(frame) = stack.pop() {
                let node = match frame {
                    Visit::Open(node) | Visit::Children(node, _) => node,
                };
                if classes.0.contains_key(&node) {
                    continue;
                }
                let Some(member) = members.0.get(&node) else {
                    return Err(OperatorFault::MissingInput);
                };
                let children = match member {
                    Member::Inner(_, rows) => rows.as_slice(),
                    Member::Leaf(_) => &[],
                    Member::Unknown => {
                        let _previous = classes.0.insert(node, SubtreeNodeClass::Unresolved);
                        continue;
                    }
                };
                match frame {
                    Visit::Open(_) => {
                        if !visiting.insert(node) {
                            let _previous = classes.0.insert(node, SubtreeNodeClass::Unresolved);
                            continue;
                        }
                        stack.push(Visit::Children(node, children));
                        continue;
                    }
                    Visit::Children(_, remaining) => {
                        if let Some((&last, previous)) = remaining.split_last() {
                            stack.push(Visit::Children(node, previous));
                            let child = NodeId::from(u64::from(self.at(last)));
                            if !classes.0.contains_key(&child) {
                                stack.push(Visit::Open(child));
                            }
                            continue;
                        }
                    }
                }
                let _was_visiting = visiting.remove(&node);
                let class = self.intern(fields, member, &classes, &mut index)?;
                let _previous = classes.0.insert(node, class);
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
                let (input, edges, [nodes, leaves], out) = self.active_pair();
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
                let mut members = SubtreeMembers(FxHashMap::default());
                let mut order = Vec::new();
                let mut next = Vec::new();
                while !frontier.is_empty() {
                    frontier.sort_unstable();
                    frontier.dedup();
                    for root in frontier.drain(..) {
                        let Entry::Vacant(entry) = members.0.entry(root) else {
                            continue;
                        };
                        let member = if let Some(at) =
                            leaves.find(leaf_id, u64::from(root).into()).next()
                        {
                            Member::Leaf(at)
                        } else if let Some(at) = nodes.find(node_id, u64::from(root).into()).next()
                        {
                            let mut children = RowBuffer::default();
                            edges.matching(parent, u64::from(root).into(), &mut children);
                            children.0.sort_unstable_by(|left, right| {
                                steps
                                    .iter()
                                    .map(|step| step.at(*left))
                                    .cmp(steps.iter().map(|step| step.at(*right)))
                                    .then_with(|| child.at(*left).cmp(&child.at(*right)))
                            });
                            for &row in &children.0 {
                                next.push(NodeId::from(u64::from(child.at(row))));
                            }
                            Member::Inner(at, children.0)
                        } else {
                            Member::Unknown
                        };
                        let _root = entry.insert(member);
                        order.push(root);
                    }
                    std::mem::swap(&mut next, &mut frontier);
                }
                let fields = SignatureFields {
                    leaf: &leaf_labels,
                    node: &node_labels,
                    steps: &steps,
                };
                let classes = child.classify(&fields, &order, &members)?;

                let output_columns = input.all_columns()?;
                for at in RowNumbers::try_from(input.rows())? {
                    if let Some(&SubtreeNodeClass::Assigned(class)) =
                        classes.0.get(&NodeId::from(u64::from(id.at(at))))
                    {
                        RowWriteServicePort::project_row(
                            out,
                            InternalRow::from((&output_columns, at, CellKind::Number, class)).0,
                        );
                    }
                }
                Ok(())
            })
    }
}
