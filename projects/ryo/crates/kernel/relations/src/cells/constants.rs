//! Cell storage layout guarantees.
// The per-cell representation is part of the measured reference contract.
const _: () = assert!(
    size_of::<super::types::Value>() == 16,
    "a relation cell occupies sixteen bytes"
);
