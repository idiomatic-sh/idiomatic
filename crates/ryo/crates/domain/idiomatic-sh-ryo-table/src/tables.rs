//! Table traits, shapes and logical values.

mod cell_word;
mod column_name;
mod column_number;
pub mod constants;
mod count;
pub mod errors;
#[cfg(test)]
mod errors_test;
mod half;
pub mod interface;
mod name_text;
mod offset;
mod position;
mod row_count;
mod row_number;
pub mod shape;
pub mod types;
pub mod word_map;
