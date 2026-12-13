//! Read a finished syntax tree and lazily build its indexes.

use super::types::{
    AttachedRoot, ChildOrdinal, ElementForm, FieldCode, Implied, KindBits, KindsPresent,
};
use crate::tree_text::interface::TreeText;
use ryo_table::{ByteSpan, Count, Offset, Position};

/// Supply independent reusable trees bound to the caller's instrumentation.
pub trait FileTrees: Clone + Send + Sync + 'static
where
    super::types::FileTree<Self::Instruments>: TreeRead,
{
    /// Worker kit shared by the tree and its lazily built indexes.
    type Instruments: instrumentation::Instruments;

    /// Allocate empty tree state for one worker.
    #[must_use = "reuse this tree across files handled by the worker"]
    fn empty(&self) -> super::types::FileTree<Self::Instruments>;
}

/// Read a finished syntax tree and lazily build its indexes.
pub trait TreeRead: TreeText {
    /// The element's kind.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.kind_of(0.into()), 3.into());
    /// ```
    fn kind_of(&self, at: Position) -> KindBits;
    /// The element's parent.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.parent_of(1.into()), 0.into());
    /// ```
    fn parent_of(&self, at: Position) -> Position;
    /// The element's byte span in the file.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// let span = tree.span_of(1.into());
    /// assert_eq!((span.start, span.end), (1.into(),3.into()));
    /// ```
    fn span_of(&self, at: Position) -> ByteSpan;
    /// The field the element fills in its parent, or `NO_FIELD`.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.field_of(1.into()), 2.into());
    /// ```
    fn field_of(&self, at: Position) -> FieldCode;
    /// The element's place among its parent's children; operators read `NodeColumn::Ordinal` through it.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.ordinal_of(1.into()), 0.into());
    /// ```
    fn ordinal_of(&self, at: Position) -> ChildOrdinal;
    /// Node or token at this segment’s first-token boundary.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.form_of(1.into()), ryo_tree::ElementForm::Token);
    /// ```
    fn form_of(&self, at: Position) -> ElementForm;
    /// Whether the element is a node the grammar implies with no text.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.implied_of(0.into()), ryo_tree::Implied::No);
    /// ```
    fn implied_of(&self, at: Position) -> Implied;
    /// The id after the element's last descendant node (the id after itself for a token): tokens are numbered after
    /// the nodes of their segment, so a node's subtree end counts its descendant nodes only.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.subtree_end_of(0.into()), 1.into());
    /// ```
    fn subtree_end_of(&self, at: Position) -> Position;
    /// The element's children, nodes and tokens merged in source order; an embedded root is not among its host's.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.children_of(0.into()), &[1.into()]);
    /// ```
    fn children_of(&self, at: Position) -> &[Position];
    /// The parent probe: the element's children and the embedded roots attached to it, each whose parent it is; the
    /// attached list is built on the first ask, once per file. Operators' Child reads call it.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert!(tree.child_rows(0.into()).eq([1.into()]));
    /// ```
    fn child_rows(&self, at: Position) -> impl Iterator<Item = Position> + '_;
    /// Nonzero self-parented positions with their fields, in position order. Built on first finished request.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.attached_roots(), &[]);
    /// ```
    fn attached_roots(&self) -> &[AttachedRoot];
    /// Every element of one kind, in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.ids_of_kind(5.into()), &[1.into()]);
    /// ```
    fn ids_of_kind(&self, kind: KindBits) -> &[Position];
    /// Every element filling one field, in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.ids_of_field(2.into()), &[1.into()]);
    /// ```
    fn ids_of_field(&self, field: FieldCode) -> &[Position];
    /// The elements that start at an offset, in element order, from the start probe (a `ColumnIndex` of the start
    /// offsets, built on the first ask, once per file); none where no element starts. The inverse of `span_of`.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert!(tree.starting_at(1.into()).eq([1.into()]));
    /// ```
    fn starting_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_;
    /// The elements that end at an offset, from the end probe, as `starting_at`.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert!(tree.ending_at(3.into()).eq([0.into(),1.into()]));
    /// ```
    fn ending_at(&self, at: Offset) -> impl Iterator<Item = Position> + '_;
    /// The set of kinds the tree holds; a screen skips a file whose kinds a rule cannot match.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(ryo_tree::tree_read::service::kinds(tree.kinds_present()).count(), 2);
    /// ```
    fn kinds_present(&self) -> &KindsPresent;
    /// How many nodes the file segment holds, excluding embedded nodes.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(usize::from(tree.node_count()), 1);
    /// ```
    fn node_count(&self) -> Count;
    /// How many elements (nodes and tokens) the tree holds.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(usize::from(tree.element_count()), 2);
    /// ```
    fn element_count(&self) -> Count;
    /// The id after the last element of the file's own tree: the first embedded segment's root, or the element count.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeText as _, TreeWrite as _, tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree, 8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.token(5.into(),2.into(),1.into(),3.into()); sink.leave_node(3.into());
    /// # let tree=finished(&mut sink);
    /// assert_eq!(tree.own_end(), 2.into());
    /// ```
    fn own_end(&self) -> Position;
}
