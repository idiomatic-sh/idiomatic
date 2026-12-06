//! Executable table contracts.
#![cfg(test)]
#[path = "suites/row_lookup/contract.rs"]
mod row_lookup;
#[path = "suites/store_factory/contract.rs"]
mod store_factory;
#[path = "support/store_factory/fake.rs"]
mod store_factory_fake;
#[path = "suites/table/contract.rs"]
mod table;
#[path = "support/tables/fake.rs"]
mod tables_fake;
