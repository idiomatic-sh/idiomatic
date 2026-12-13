//! Write nodes and tokens in parser traversal order.

use crate::tree_read::types::{
    DiagnosticMetadata, EmbeddedRoot, EmbeddedText, FieldCode, KindBits, PropertyId,
    SyntaxAcceptance,
};
use ryo_table::{NameText, Offset, Position};

/// Write nodes and tokens in parser traversal order.
pub trait TreeWrite {
    /// Opens a node at a byte offset; its id is the next node id in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_node(3.into(),2.into(),1.into());
    /// assert_eq!(finished(&mut sink).parent_of(1.into()),0.into());
    /// ```
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    /// Opens a node the grammar implies, with no text of its own.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_implied_node(2.into(),0.into());
    /// assert_eq!(finished(&mut sink).implied_of(1.into()),ryo_tree::Implied::Yes);
    /// ```
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);
    /// Opens an implied node whose source location is absent: its span is `NO_SPAN` and stays so.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_unlocated_node(2.into(),0.into());
    /// assert_eq!(finished(&mut sink).span_of(1.into()),ryo_table::NO_SPAN);
    /// ```
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode);
    /// Closes the open node at a byte offset.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.leave_node(7.into());
    /// assert_eq!(finished(&mut sink).span_of(0.into()).end,7.into());
    /// ```
    fn leave_node(&mut self, end: Offset);
    /// Writes a plain token, retaining its logical bytes when an embedded range is available.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.token(5.into(),2.into(),1.into(),3.into());
    /// assert_eq!(finished(&mut sink).form_of(1.into()),ryo_tree::ElementForm::Token);
    /// ```
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    /// Writes a token with the decoded text the parser's library gave it (an escaped string).
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.decoded_token(5.into(),0.into(),1.into(),2.into(),"é".into());
    /// assert_eq!(finished(&mut sink).decoded_of(1.into()),ryo_tree::TokenText::Decoded("é".into()));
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
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.node_property(2.into(),"field".into());
    /// assert_eq!(finished(&mut sink).property_of(0.into(),2.into()),ryo_tree::PropertyText::Recorded("field".into()));
    /// ```
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>);
    /// Records a property formatted in place, with no intermediate string.
    ///
    /// # Errors
    ///
    /// Returns the formatter’s error and preserves the previous property value.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.node_property_fmt(2.into(),format_args!("field {}",4)).unwrap();
    /// assert_eq!(finished(&mut sink).property_of(0.into(),2.into()),ryo_tree::PropertyText::Recorded("field 4".into()));
    /// ```
    fn node_property_fmt(
        &mut self,
        property: PropertyId,
        text: std::fmt::Arguments<'_>,
    ) -> std::fmt::Result;
    /// Records a diagnostic over a byte span.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.diagnose(2.into(),3.into(),"unexpected token".into());
    /// assert_eq!(usize::from(finished(&mut sink).syntax_error_count()),1);
    /// ```
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>);
    /// Records a diagnostic with its phase, impact and code.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// let metadata=ryo_tree::DiagnosticMetadata { phase:ryo_tree::DiagnosticPhase::Validation, impact: ryo_tree::TreeImpact::Preserved, code:"syntax".into() };
    /// sink.diagnose_with_metadata(2.into(),3.into(),"unexpected token".into(),metadata);
    /// assert_eq!(finished(&mut sink).diagnostics().next().unwrap().metadata,metadata);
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
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.set_syntax_acceptance(ryo_tree::SyntaxAcceptance::Accepted);
    /// assert_eq!(finished(&mut sink).acceptance_of(),ryo_tree::SyntaxAcceptance::Accepted);
    /// ```
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance);
    /// Starts an embedded segment under a host node; answers its root.
    ///
    /// ```
    /// # use ryo_tree::{FileTreeFactory, FileTrees as _,TreeRead as _,TreeText as _,TreeWrite as _,tree_write::service::{finished,writer}};
    /// # let mut tree=FileTreeFactory::new(instrumentation::Off).empty(); let mut sink=writer(&mut tree,8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.leave_node(1.into());
    /// let root=sink.embed(0.into(),ryo_tree::EmbeddedText{text:"a".into(),mapping:ryo_tree::EmbeddedMapping::WholeHost});
    /// sink.enter_node(2.into(),0.into(),0.into()); sink.leave_node(1.into());
    /// assert_eq!(finished(&mut sink).parent_of(root.0),0.into());
    /// ```
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot;
}

/// Complete a write pass or classify its fields before lending the finished tree to readers.
pub trait TreePublication<I>: TreeWrite {
    /// Close open nodes, publish derived indexes once and lend the completed tree.
    fn finished(&mut self) -> &crate::tree_read::types::FileTree<I>;
    /// Classify fields against a closed structure in traversal order.
    fn classify_written_fields(
        &mut self,
        classify: impl Fn(&crate::tree_read::types::FileTree<I>, Position) -> FieldCode,
    );
}
