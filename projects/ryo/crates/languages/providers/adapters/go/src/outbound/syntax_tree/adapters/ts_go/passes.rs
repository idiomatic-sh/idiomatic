//! Pure-Rust Go token, literal, qualification, lexical-binding, and preorder-walk passes over `ryo_parser_go`.

pub(super) mod bindings;
pub(super) mod bindings_scope;
pub(super) mod go_scope;
pub(super) mod literals;
pub(super) mod qualified;
pub(super) mod tokens;
pub(super) mod walk;
