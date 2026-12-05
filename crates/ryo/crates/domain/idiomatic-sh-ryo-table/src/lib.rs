#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
extern crate self as ryo_table;
#[cfg(test)]
mod contract_test;

pub mod column_index;
pub mod inline_key;
pub mod store_factory;
pub mod tables;

pub use column_index::index_spare::value::IndexSpare;
pub use column_index::types::IndexKey;
pub use column_index::value::ColumnIndex;
pub use inline_key::value::InlineKey;
pub use store_factory::interface::StoreFactory;
pub use store_factory::types::WorkerShare;
pub use tables::constants::NO_SPAN;
pub use tables::errors::TableError;
pub use tables::interface::AnswerWrite;
pub use tables::interface::CarryNumbers;
pub use tables::interface::ColumnRead;
pub use tables::interface::StoredRead;
pub use tables::interface::TableFill;
pub use tables::interface::TableRead;
pub use tables::interface::TableWrite;
pub use tables::interface::Tables;
pub use tables::shape::value::Shape;
pub use tables::types::AnswerLocation;
pub use tables::types::ByteSpan;
pub use tables::types::CellKind;
pub use tables::types::CellWord;
pub use tables::types::ColumnName;
pub use tables::types::ColumnNumber;
pub use tables::types::Count;
pub use tables::types::FileRenumbering;
pub use tables::types::Half;
pub use tables::types::KeyReach;
pub use tables::types::MatchedRows;
pub use tables::types::NameText;
pub use tables::types::Offset;
pub use tables::types::PopulationEquality;
pub use tables::types::Position;
pub use tables::types::RowCount;
pub use tables::types::RowHit;
pub use tables::types::RowNumber;
pub use tables::types::ShapeColumn;
pub use tables::types::WordRenumbering;
pub use tables::word_map::reserved_words::value::ReservedWords;
pub use tables::word_map::value::WordMap;
