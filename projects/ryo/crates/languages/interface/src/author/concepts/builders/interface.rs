//! Contract for writing nodes, tokens, properties, and diagnostics into a `TableBuilder`.
use crate::author::concepts::element_reads::types::{Elements, TableBuilder};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_relations::row_writer::types::ReportText;
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::{KindBits, PropertyId};
use std::fmt::{Arguments, Result as FmtResult};

/// Populates one file's `Elements` and `Symbols` through a `TableBuilder`.
pub trait BuildersServicePort {
    /// Appends a token of `kind` spanning `start..end` together with its parser-decoded `decoded` text.
    fn decoded_token(
        &self,
        builder: &mut TableBuilder<'_>,
        kind: KindBits,
        start: Offset,
        end: Offset,
        decoded: NameText<'_>,
    );

    /// Records an untyped parser diagnostic over `start..end` with conservative incomplete defaults.
    fn diagnose(
        &self,
        builder: &mut TableBuilder<'_>,
        message: ReportText<'_>,
        start: Offset,
        end: Offset,
    );

    /// Opens a node of `kind` starting at `start`; subsequent elements become its children.
    fn enter_node(&self, builder: &mut TableBuilder<'_>, kind: KindBits, start: Offset);

    /// Closes the innermost open node at `end` and records its descendant count.
    fn leave_node(&self, builder: &mut TableBuilder<'_>, end: Offset);

    /// Records a scalar string `value` for `property` on the innermost open node.
    fn node_property(
        &self,
        builder: &mut TableBuilder<'_>,
        property: PropertyId,
        value: NameText<'_>,
    );

    /// Formats a scalar `value` directly into retained property storage on the innermost open node.
    ///
    /// # Errors
    ///
    /// Returns any formatting error raised by `value`, rolling back partial bytes atomically.
    fn node_property_fmt(
        &self,
        builder: &mut TableBuilder<'_>,
        property: PropertyId,
        value: Arguments<'_>,
    ) -> FmtResult;

    /// Clears `elements` and shrinks buffers that grew past their soft caps.
    fn clear_elements(&self, elements: &mut Elements);

    /// Clears `elements` and `symbols` and opens a `TableBuilder` over `source`.
    fn table_builder<'a>(
        &self,
        elements: &'a mut Elements,
        symbols: &'a mut Symbols,
        source: ByteSlice<'a>,
    ) -> TableBuilder<'a>;

    /// Appends a token of `kind` spanning `start..end` and interns its source spelling.
    fn token(&self, builder: &mut TableBuilder<'_>, kind: KindBits, start: Offset, end: Offset);
}
