//! Write nodes and tokens in parser traversal order.

use crate::tree_read::types::{
    DiagnosticMetadata, EmbeddedRoot, EmbeddedText, FieldCode, KindBits, PropertyId,
    SyntaxAcceptance,
};
use ryo_table::table::types::{NameText, Offset, Position};
use std::fmt::{Arguments, Result as FmtResult};

/// Write nodes and tokens in parser traversal order.
pub trait TreeEventsServicePort {
    /// Opens a node at a byte offset; its id is the next node id in pre-order.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_node(3.into(),2.into(),1.into());
    /// assert_eq!(sink.finished().parent_of(1.into()),0.into());
    /// ```
    fn enter_node(&mut self, kind: KindBits, field: FieldCode, start: Offset);
    /// Opens a node the grammar implies, with no text of its own.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_implied_node(2.into(),0.into());
    /// assert_eq!(sink.finished().implied_of(1.into()),ryo_tree::tree_read::types::Implied::Yes);
    /// ```
    fn enter_implied_node(&mut self, kind: KindBits, field: FieldCode);
    /// Opens an implied node whose source location is absent: its span is `NO_SPAN` and stays so.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.enter_unlocated_node(2.into(),0.into());
    /// assert_eq!(sink.finished().span_of(1.into()),ryo_table::table::types::ByteSpan::NO_SPAN);
    /// ```
    fn enter_unlocated_node(&mut self, kind: KindBits, field: FieldCode);
    /// Closes the open node at a byte offset.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.leave_node(7.into());
    /// assert_eq!(sink.finished().span_of(0.into()).end,7.into());
    /// ```
    fn leave_node(&mut self, end: Offset);
    /// Writes a plain token, retaining its logical bytes when an embedded range is available.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.token(5.into(),2.into(),1.into(),3.into());
    /// assert_eq!(sink.finished().form_of(1.into()),ryo_tree::tree_read::types::ElementForm::Token);
    /// ```
    fn token(&mut self, kind: KindBits, field: FieldCode, start: Offset, end: Offset);
    /// Writes a token with the decoded text the parser's library gave it (an escaped string).
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.decoded_token(5.into(),0.into(),1.into(),2.into(),"é".into());
    /// assert_eq!(sink.finished().decoded_of(1.into()),ryo_tree::tree_read::types::TokenText::Decoded("é".into()));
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
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.node_property(2.into(),"field".into());
    /// assert_eq!(sink.finished().property_of(0.into(),2.into()),ryo_tree::tree_read::types::PropertyText::Recorded("field".into()));
    /// ```
    fn node_property(&mut self, property: PropertyId, text: NameText<'_>);
    /// Records a property formatted in place, with no intermediate string.
    ///
    /// # Errors
    ///
    /// Returns the formatter’s error and preserves the previous property value.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.node_property_fmt(2.into(),format_args!("field {}",4)).unwrap();
    /// assert_eq!(sink.finished().property_of(0.into(),2.into()),ryo_tree::tree_read::types::PropertyText::Recorded("field 4".into()));
    /// ```
    fn node_property_fmt(&mut self, property: PropertyId, text: Arguments<'_>) -> FmtResult;
    /// Records a diagnostic over a byte span.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.diagnose(2.into(),3.into(),"unexpected token".into());
    /// assert_eq!(usize::from(sink.finished().syntax_error_count()),1);
    /// ```
    fn diagnose(&mut self, start: Offset, end: Offset, message: NameText<'_>);
    /// Records a diagnostic with its phase, impact and code.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// let metadata=ryo_tree::tree_read::types::DiagnosticMetadata { phase:ryo_tree::tree_read::types::DiagnosticPhase::Validation, impact: ryo_tree::tree_read::types::TreeImpact::Preserved, code:"syntax".into() };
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
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Accepted);
    /// assert_eq!(sink.finished().acceptance_of(),ryo_tree::tree_read::types::SyntaxAcceptance::Accepted);
    /// ```
    fn set_syntax_acceptance(&mut self, acceptance: SyntaxAcceptance);
    /// Starts an embedded segment under a host node; answers its root.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(1.into(),0.into(),0.into());
    /// sink.leave_node(1.into());
    /// let root=sink.embed(0.into(),ryo_tree::tree_read::types::EmbeddedText{text:"a".into(),mapping:ryo_tree::tree_read::types::EmbeddedMapping::WholeHost});
    /// sink.enter_node(2.into(),0.into(),0.into()); sink.leave_node(1.into());
    /// assert_eq!(sink.finished().parent_of(root.0),0.into());
    /// ```
    /// # Panics
    /// Materialize any requested deferred tokens before starting another segment.
    fn embed(&mut self, host: Position, text: EmbeddedText<'_>) -> EmbeddedRoot;
}
