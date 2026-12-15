//! External trybuild input. The declaration is complete and lacks only the catalog's membership conversion.
use ryo_relations::catalog::types::{SyntaxChild, SyntaxChildColumn, SyntaxChildRow};
use ryo_relations::{catalog::interface::RelationsItem, catalog::types::{Class, Column, FactForm, Relation, RelationNotes, RowScope, TreeColumn}};
use ryo_table::table::types::CellKind;

/// Represents an item that the external crate owns.
struct Local;

impl RelationsItem for Local {
    type Column = SyntaxChildColumn;
    type Row = SyntaxChildRow;
    type Words = <SyntaxChild as RelationsItem>::Words;

    const CLASS: Class = SyntaxChild::CLASS;
    const FORM: FactForm = FactForm::NodeTable(ryo_relations::catalog::types::NodeExtent::Own);
    const COLUMNS: &'static [Column] = SyntaxChild::COLUMNS;
    const KEYS: &'static [Column] = SyntaxChild::KEYS;
    const NODE_COLUMNS: &'static [TreeColumn<SyntaxChildColumn>] = SyntaxChild::NODE_COLUMNS;
    const NOTES: RelationNotes = SyntaxChild::NOTES;
    const SCOPE: RowScope = SyntaxChild::SCOPE;

    const TYPED_COLUMNS: &'static [SyntaxChildColumn] = SyntaxChild::TYPED_COLUMNS;
    fn kinds() -> &'static [CellKind] { SyntaxChild::kinds() }
    fn kind(&self, column: SyntaxChildColumn) -> CellKind { SyntaxChild.kind(column) }
    fn relation() -> Relation { SyntaxChild::relation() }
    fn words(row: SyntaxChildRow) -> <SyntaxChild as RelationsItem>::Words { SyntaxChild::words(row) }
}

fn main() {}
