//! Borrow recorded text, diagnostics and embedded segments.

use crate::tree_read::types::{
    Diagnostic, EmbeddedSpan, PropertyId, PropertyText, SyntaxAcceptance, TokenText,
};
use ryo_table::table::types::{Count, Position};

/// Borrow recorded text, diagnostics and embedded segments.
pub trait TreeReportsServicePort {
    /// Explicit decoded text, then an available embedded logical range, otherwise `AsWritten`.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.decoded_token(5.into(),0.into(),0.into(),1.into(),"x".into());
    /// # sink.node_property(2.into(),"name".into()); sink.diagnose(0.into(),1.into(),"bad input".into());
    /// # sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Rejected); sink.leave_node(1.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.decoded_of(1.into()), ryo_tree::tree_read::types::TokenText::Decoded("x".into()));
    /// ```
    fn decoded_of(&self, at: Position) -> TokenText<'_>;
    /// A recorded property of a node: `Recorded` with its text, `Unrecorded` when the node has none.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.decoded_token(5.into(),0.into(),0.into(),1.into(),"x".into());
    /// # sink.node_property(2.into(),"name".into()); sink.diagnose(0.into(),1.into(),"bad input".into());
    /// # sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Rejected); sink.leave_node(1.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.property_of(0.into(),2.into()), ryo_tree::tree_read::types::PropertyText::Recorded("name".into()));
    /// ```
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_>;
    /// Every diagnostic the parser recorded, in order; read by the language's syntax error rows.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.decoded_token(5.into(),0.into(),0.into(),1.into(),"x".into());
    /// # sink.node_property(2.into(),"name".into()); sink.diagnose(0.into(),1.into(),"bad input".into());
    /// # sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Rejected); sink.leave_node(1.into());
    /// # let tree=sink.finished();
    /// let diagnostic=tree.diagnostics().next().unwrap();
    /// assert_eq!(<&str>::from(diagnostic.message), "bad input");
    /// ```
    fn diagnostics(&self) -> impl ExactSizeIterator<Item = Diagnostic<'_>> + '_;
    /// Every embedded segment (a region parsed as a tree inside its host node), in order.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.decoded_token(5.into(),0.into(),0.into(),1.into(),"x".into());
    /// # sink.node_property(2.into(),"name".into()); sink.diagnose(0.into(),1.into(),"bad input".into());
    /// # sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Rejected); sink.leave_node(1.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.embedded_segments().count(), 0);
    /// ```
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_;
    /// Whether the parser accepted the file; execute reads it for every file.
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.decoded_token(5.into(),0.into(),0.into(),1.into(),"x".into());
    /// # sink.node_property(2.into(),"name".into()); sink.diagnose(0.into(),1.into(),"bad input".into());
    /// # sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Rejected); sink.leave_node(1.into());
    /// # let tree=sink.finished();
    /// assert_eq!(tree.acceptance_of(), ryo_tree::tree_read::types::SyntaxAcceptance::Rejected);
    /// ```
    fn acceptance_of(&self) -> SyntaxAcceptance;
    /// How many diagnostics the parser recorded, of every phase (parse and validation).
    ///
    /// ```
    /// # use ryo_tree::{tree_read::{interface::TreeReadServicePort as _,types::*},tree_reports::interface::TreeReportsServicePort as _,tree_events::interface::TreeEventsServicePort as _};
    /// # use instrumentation::Off;
    /// # use ryo_tree::{numbering, tree_lookup, tree_read, tree_text, tree_write};
    /// # let indexes = ryo_table::row_lookup::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    /// # let lookup = tree_lookup::factory::new(Off, indexes, numbering::factory::new(Off), tree_text::factory::new(Off));
    /// # let mut tree = tree_read::factory::new(Off, numbering::factory::new(Off), lookup, tree_write::factory::new(Off)); let sink=tree.writer(8.into());
    /// # sink.enter_node(3.into(),0.into(),0.into()); sink.decoded_token(5.into(),0.into(),0.into(),1.into(),"x".into());
    /// # sink.node_property(2.into(),"name".into()); sink.diagnose(0.into(),1.into(),"bad input".into());
    /// # sink.set_syntax_acceptance(ryo_tree::tree_read::types::SyntaxAcceptance::Rejected); sink.leave_node(1.into());
    /// # let tree=sink.finished();
    /// assert_eq!(usize::from(tree.syntax_error_count()),1);
    /// ```
    fn syntax_error_count(&self) -> Count;
}
