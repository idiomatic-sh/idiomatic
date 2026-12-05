#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
extern crate self as ryo_table;

pub mod row_key;
pub mod row_lookup;
pub mod store_factory;
pub mod table;

pub use row_key::types::InlineKey;
pub use row_lookup::types::ColumnIndex;
pub use row_lookup::types::IndexKey;
pub use row_lookup::types::IndexSpare;
pub use store_factory::interface::StoreFactory;
pub use store_factory::types::WorkerShare;
pub use table::constants::NO_SPAN;
pub use table::errors::TableError;
pub use table::interface::AnswerWrite;
pub use table::interface::CarryNumbers;
pub use table::interface::ColumnRead;
pub use table::interface::StoredRead;
pub use table::interface::TableFill;
pub use table::interface::TableRead;
pub use table::interface::TableWrite;
pub use table::interface::Tables;
pub use table::schema::Shape;
pub use table::types::AnswerLocation;
pub use table::types::ByteSpan;
pub use table::types::CellKind;
pub use table::types::CellWord;
pub use table::types::ColumnName;
pub use table::types::ColumnNumber;
pub use table::types::Count;
pub use table::types::FileRenumbering;
pub use table::types::Half;
pub use table::types::KeyReach;
pub use table::types::MatchedRows;
pub use table::types::NameText;
pub use table::types::Offset;
pub use table::types::PopulationEquality;
pub use table::types::Position;
pub use table::types::ReservedWords;
pub use table::types::RowCount;
pub use table::types::RowHit;
pub use table::types::RowNumber;
pub use table::types::ShapeColumn;
pub use table::types::WordMap;
pub use table::types::WordRenumbering;
