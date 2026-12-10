//! Independent parser-library fixtures for the `toml_parser` adapter: event recording, tree walk, and semantic oracle.

mod events;
pub(crate) mod oracle;
pub(crate) mod walk;
