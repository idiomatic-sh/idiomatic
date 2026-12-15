//! Write nodes and tokens in parser traversal order.

use super::types::FileTreeWriter;
use crate::tree_read::types::{
    DiagnosticMetadata, EmbeddedRoot, EmbeddedText, FieldCode, FileTree, KindBits, KindSet,
    PropertyId, SyntaxAcceptance,
};
use ryo_table::table::types::{Count, NameText, Offset, Position};

/// Write nodes and tokens in parser traversal order.
pub trait TreeWrite {
    /// Opens a node at a byte offset; its id is the next node id in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_node(3.into(),2.into(),1.into());
    /// assert_eq!(sink.finished().parent_of(1.into()),0.into());
    /// ```
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    /// Opens a node the grammar implies, with no text of its own.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_implied_node(2.into(),0.into());
    /// assert_eq!(sink.finished().implied_of(1.into()),ryo_tree::Implied::Yes);
    /// ```
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);
    /// Opens an implied node whose source location is absent: its span is `NO_SPAN` and stays so.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_unlocated_node(2.into(),0.into());
    /// assert_eq!(sink.finished().span_of(1.into()),ryo_table::table::types::ByteSpan::NO_SPAN);
    /// ```
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode);
    /// Closes the open node at a byte offset.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.leave_node(7.into());
    /// assert_eq!(sink.finished().span_of(0.into()).end,7.into());
    /// ```
    fn leave_node(&mut self, end: Offset);
    /// Writes a plain token, retaining its logical bytes when an embedded range is available.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.token(5.into(),2.into(),1.into(),3.into());
    /// assert_eq!(sink.finished().form_of(1.into()),ryo_tree::ElementForm::Token);
    /// ```
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    /// Writes a token with the decoded text the parser's library gave it (an escaped string).
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.decoded_token(5.into(),0.into(),1.into(),2.into(),"é".into());
    /// assert_eq!(sink.finished().decoded_of(1.into()),ryo_tree::TokenText::Decoded("é".into()));
    /// ```
    fn decoded_token(
        &mut self,
        kind: KindBits,
        field: FieldCode,
        start: Offset,
        end: Offset,
        text: NameText<'_>,
    );
    /// Records a property on the open node.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.node_property(2.into(),"field".into());
    /// assert_eq!(sink.finished().property_of(0.into(),2.into()),ryo_tree::PropertyText::Recorded("field".into()));
    /// ```
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>);
    /// Records a property formatted in place, with no intermediate string.
    ///
    /// # Errors
    ///
    /// Returns the formatter’s error and preserves the previous property value.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.node_property_fmt(2.into(),format_args!("field {}",4)).unwrap();
    /// assert_eq!(sink.finished().property_of(0.into(),2.into()),ryo_tree::PropertyText::Recorded("field 4".into()));
    /// ```
    fn node_property_fmt(
        &mut self,
        property: PropertyId,
        text: std::fmt::Arguments<'_>,
    ) -> std::fmt::Result;
    /// Records a diagnostic over a byte span.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.diagnose(2.into(),3.into(),"unexpected token".into());
    /// assert_eq!(usize::from(sink.finished().syntax_error_count()),1);
    /// ```
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>);
    /// Records a diagnostic with its phase, impact and code.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// let metadata=ryo_tree::DiagnosticMetadata { phase:ryo_tree::DiagnosticPhase::Validation, impact: ryo_tree::TreeImpact::Preserved, code:"syntax".into() };
    /// sink.diagnose_with_metadata(2.into(),3.into(),"unexpected token".into(),metadata);
    /// assert_eq!(sink.finished().diagnostics().next().unwrap().metadata,metadata);
    /// ```
    fn diagnose_with_metadata(
        &mut self,
        start: Offset,
        end: Offset,
        message: NameText<'_>,
        metadata: DiagnosticMetadata,
    );
    /// Records whether the parser accepted the file.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.set_syntax_acceptance(ryo_tree::SyntaxAcceptance::Accepted);
    /// assert_eq!(sink.finished().acceptance_of(),ryo_tree::SyntaxAcceptance::Accepted);
    /// ```
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance);
    /// Starts an embedded segment under a host node; answers its root.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.leave_node(1.into());
    /// let root=sink.embed(0.into(),ryo_tree::EmbeddedText{text:"a".into(),mapping:ryo_tree::EmbeddedMapping::WholeHost});
    /// sink.enter_node(2.into(),0.into(),0.into()); sink.leave_node(1.into());
    /// assert_eq!(sink.finished().parent_of(root.0),0.into());
    /// ```
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot;
}

/// Start a parser pass using existing tree storage.
pub trait TreeWriteServicePort<I, L> {
    /// Clear all per-file columns and lazy indexes, shrinking only buffers that grew past soft caps.
    fn clear(&mut self);
    /// Begin a parser pass, preserving the previous file's column capacity.
    ///
    /// ```
    /// use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeWrite as _};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(8.into());
    /// sink.enter_node(7.into(),0.into(),0.into()); sink.leave_node(1.into());
    /// assert_eq!(sink.finished().kind_of(0.into()), 7.into());
    /// ```
    fn writer(&mut self, kinds: Count) -> FileTreeWriter<'_, I, L>;
    /// Build additional structural summaries and nearest enclosing kinds in the same pass.
    ///
    /// ```
    /// use ryo_tree::{FileTreeFactory, FileTrees as _, KindSet, TreeRead as _, TreeWrite as _};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.structured_writer(4.into(), &[KindSet::default()]);
    /// sink.enter_node(1.into(),0.into(),0.into()); sink.leave_node(1.into());
    /// assert_eq!(sink.finished().kind_of(0.into()),1.into());
    /// ```
    fn structured_writer(&mut self, kinds: Count, sets: &[KindSet]) -> FileTreeWriter<'_, I, L>;
}

/// Complete a write pass or classify fields before lending the finished tree to readers.
pub trait TreePublication<I, L>: TreeWrite {
    /// Close any remaining nodes and lend the tree without copying columns.
    ///
    /// ```
    /// use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeWrite as _};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(2.into());
    /// sink.enter_node(1.into(),0.into(),0.into()); sink.token(0.into(),0.into(),0.into(),1.into());
    /// assert_eq!(sink.finished().children_of(0.into()), &[1.into()]);
    /// ```
    fn finished(&mut self) -> &FileTree<I, L>;
    /// Classify the completed structure, publishing field postings in traversal order.
    ///
    /// ```
    /// use ryo_tree::{FileTreeFactory, FileTrees as _, TreeRead as _, TreeWrite as _};
    /// # use ryo_tree::tree_write::interface::{TreeWriteServicePort as _,TreePublication as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let lookup=ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup();
    /// let mut tree=FileTreeFactory::new(instrumentation::Off, lookup).empty(); let mut sink=tree.writer(4.into());
    /// sink.enter_node(1.into(),0.into(),0.into()); sink.token(3.into(),0.into(),0.into(),1.into()); sink.leave_node(1.into());
    /// sink.classify_written_fields(|read,id| if read.kind_of(id)==3.into() {2.into()} else {0.into()});
    /// assert_eq!(sink.finished().ids_of_field(2.into()), &[1.into()]);
    /// ```
    fn classify_written_fields(
        &mut self,
        classify: impl Fn(&FileTree<I, L>, Position) -> FieldCode,
    );
}
