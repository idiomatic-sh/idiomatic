#![no_main]

use asymptote_core::outbound::manifest::{factory, interface::ManifestPort, types::ManifestText};
use libfuzzer_sys::fuzz_target;

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }
    if let Ok(text) = std::str::from_utf8(data) {
        drop(factory::toml().parse(&ManifestText(text.into())));
    }
});
