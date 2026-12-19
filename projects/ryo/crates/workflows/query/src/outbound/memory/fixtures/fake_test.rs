//! Runs the shared `MemoryOutboundPort` contract and error-variant proofs against [`MemoryFake`].
use super::super::super::errors::MemoryError;
use super::super::super::interface::MemoryOutboundPort as _;
use super::super::super::types::{MemoryBytes, MemoryFailure};
use super::MemoryFake;

#[test]
fn passes_contract() {
    crate::outbound::memory::fixtures::contract::check(&MemoryFake::with_bytes(
        MemoryBytes::from(64_u64 * 1024_u64 * 1024_u64),
        MemoryBytes::from(8_u64 * 1024_u64 * 1024_u64),
    ));
}

#[test]
fn fake_covers_every_memory_error_variant() {
    let errors = [
        MemoryError::Unreadable {
            reason: MemoryFailure::from(String::from("pid lookup failed")),
        },
        MemoryError::NoneAvailable,
        MemoryError::MoreThanAvailable {
            asked: MemoryBytes::from(4096_u64),
            available: MemoryBytes::from(1024_u64),
        },
    ];
    for error in errors {
        let fake = MemoryFake::scripted(Err(error.clone()), Err(error.clone()));
        let budget_err = fake.budget().expect_err("budget returns scripted error");
        let resident_err = fake
            .resident_bytes()
            .expect_err("resident_bytes returns scripted error");
        assert_eq!(budget_err, error);
        assert_eq!(resident_err, error);
        let rendered = error.to_string();
        match error {
            MemoryError::Unreadable { .. } => {
                assert!(rendered.contains("cannot read the machine's memory: pid lookup failed"));
            }
            MemoryError::NoneAvailable => {
                assert_eq!(rendered, "the system reports no available memory");
            }
            MemoryError::MoreThanAvailable { .. } => {
                assert_eq!(rendered, "4096 bytes asked for, 1024 available");
            }
        }
    }
}
