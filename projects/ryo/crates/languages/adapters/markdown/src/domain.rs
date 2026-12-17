//! The domain of the Markdown language: its concepts, with no IO and no ports.

pub(crate) mod buffers;
pub(crate) mod extras;
pub(crate) mod file_view;
pub(crate) mod inline_prose;
pub(crate) mod labels;
pub(crate) mod language;
pub(crate) mod model;
pub(crate) mod nodes;
pub(crate) mod relations;
pub(crate) mod syntax;
pub(crate) mod tokens;
pub(crate) mod walked_model;
pub(crate) mod walked_prose;
