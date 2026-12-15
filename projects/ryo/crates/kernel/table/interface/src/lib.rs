#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod answer_write;
pub mod column_pool;
pub mod column_read;
pub mod factory;
pub mod fill_writer;
pub mod pack_tables;
pub mod row_key;
pub mod row_lookup;
pub mod stored_read;
pub mod table;
pub mod table_columns;
pub mod table_fill;
pub mod table_read;
pub mod table_write;
pub mod tables;
pub mod worker_tables;
