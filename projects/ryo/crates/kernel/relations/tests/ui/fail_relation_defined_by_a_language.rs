//! External trybuild input. The declaration is complete and lacks only the catalog's membership conversion.
use ryo_relations::catalog::{schema::{SyntaxChild, SyntaxChildColumn, SyntaxChildRow}, types::NodeExtent};
use ryo_relations::{catalog::interface::RelationsItem, catalog::types::{Class, Column, FactForm, Relation, RelationNotes, RowScope, TreeColumn}};
use ryo_table::table::types::CellKind;

/// Represents an item that the external crate owns.
struct Local;

impl RelationsItem for Local {
    type Column = SyntaxChildColumn;
    type Row = SyntaxChildRow;
    type Words = <SyntaxChild as RelationsItem>::Words;

    const CLASS: Class = SyntaxChild::CLASS;
    const FORM: FactForm = FactForm::NodeTable(NodeExtent::Own);
    const COLUMNS: &'static [Column] = SyntaxChild::COLUMNS;
    const KEYS: &'static [Column] = SyntaxChild::KEYS;
    const NODE_COLUMNS: &'static [TreeColumn<SyntaxChildColumn>] = SyntaxChild::NODE_COLUMNS;
    const NOTES: RelationNotes = SyntaxChild::NOTES;
    const SCOPE: RowScope = SyntaxChild::SCOPE;

    const TYPED_COLUMNS: &'static [SyntaxChildColumn] = SyntaxChild::TYPED_COLUMNS;
    const KINDS: &'static [CellKind] = SyntaxChild::KINDS;
    const RELATION: Relation = SyntaxChild::RELATION;
}

fn main() {}
