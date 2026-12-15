//! A public row cannot be converted to stored words outside the encoder.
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
