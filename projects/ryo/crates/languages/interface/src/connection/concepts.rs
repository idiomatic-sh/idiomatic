//! Subconcepts of the language connection layer.

pub mod declared;
pub mod facts;
pub mod file_project;
pub mod fill_binding;
pub mod fill_dispatch;
pub mod fill_item;
pub mod filler_writer;
pub mod fillers;
pub mod fixed;
pub mod keyed_fill_binding;
pub mod keyed_fill_dispatch;
pub mod keyed_fill_item;
pub mod parsed_file_visit;

pub mod language_port;
pub mod languages;
pub mod manifest;
pub mod manifest_item;
pub mod points;
pub mod project_rows;
pub mod source_words;
pub mod typed_reader;
pub mod vocabulary;
pub mod walk_engine;
