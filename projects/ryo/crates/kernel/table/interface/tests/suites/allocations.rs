//! Native module registration.
#[path = "row_key/allocations_suite.rs"]
mod row_key;
#[path = "row_lookup/allocations_suite.rs"]
mod row_lookup;
#[path = "store_factory/allocations_suite.rs"]
mod store_factory;
#[path = "table/allocations_suite.rs"]
mod table;
#[path = "table_crossing/allocations_suite.rs"]
mod table_crossing;
#[path = "table_fill/allocations_suite.rs"]
mod table_fill;
#[path = "table_handoff/allocations_suite.rs"]
mod table_handoff;
#[path = "table_interface/allocations_suite.rs"]
mod table_interface;
#[path = "table_population/allocations_suite.rs"]
mod table_population;
#[path = "table_projection/allocations_suite.rs"]
mod table_projection;
