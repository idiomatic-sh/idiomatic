#![no_main]

use asymptote_core::outbound::lock::{factory, interface::LockPort};
use asymptote_values::domain::manifest::types::ProductRoot;
use asymptote_values::domain::operations::types::OperationText;
use libfuzzer_sys::fuzz_target;

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }
    if let Ok(text) = std::str::from_utf8(data) {
        let operation = OperationText(text.into());
        let lock = factory::toml(ProductRoot::default());
        drop(lock.parse(&lock.address(&operation), &operation));
    }
});
