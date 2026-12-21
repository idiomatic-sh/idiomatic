#![no_main]

use asymptote_core::outbound::manifest::{factory, interface::ManifestPort, types::ManifestText};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        drop(factory::toml().parse(&ManifestText(text.into())));
    }
});
