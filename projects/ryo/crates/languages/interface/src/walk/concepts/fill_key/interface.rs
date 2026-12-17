//! Resolve a requested key among the provider's declared fill arms.
use ryo_relations::catalog::types::Column;
use ryo_table::table::types::Count;
/// Match the provider's declared key order.
pub trait FillKeyServicePort {
    /// One-based position of a matching arm, or zero for an undeclared key.
    fn key_ordinal(&self, declared: &[Column], requested: Column) -> Count;
}
