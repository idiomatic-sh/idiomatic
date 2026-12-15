//! Isolated DHAT checks for borrowed reads and reusable writer storage.
#[path = "locate/allocations.rs"]
mod locate;
#[path = "numbering/allocations.rs"]
mod numbering;
#[path = "tree_lookup/allocations.rs"]
mod tree_lookup;
#[path = "tree_read/allocations.rs"]
mod tree_read;
#[path = "tree_text/allocations.rs"]
mod tree_text;
#[path = "tree_write/allocations.rs"]
mod tree_write;
#[path = "trees/allocations.rs"]
mod trees;
