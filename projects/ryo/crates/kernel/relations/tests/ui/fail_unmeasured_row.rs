//! External callers cannot encode a typed row via Into or mint a populated admission witness.
use ryo_relations::catalog::schema::SyntaxChildRow;
use ryo_relations::catalog::types::CatalogMembership;
use ryo_table::table::types::CellWord;

fn store(row: SyntaxChildRow) -> [CellWord; 5] {
    row.into()
}

fn admit(row: SyntaxChildRow) -> CatalogMembership<SyntaxChildRow> {
    CatalogMembership(row)
}

fn main() {}
