#![no_main]

use asymptote_core::outbound::bmf::{factory as bmf, interface::BmfPort, types::BmfText};
use asymptote_core::outbound::junit::{factory as junit, interface::JunitPort, types::JunitText};
use asymptote_core::outbound::sarif::{factory as sarif, interface::SarifPort, types::SarifText};
use libfuzzer_sys::fuzz_target;

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }
    if let Ok(text) = std::str::from_utf8(data) {
        drop(bmf::json().read(&BmfText(text.into())));
        drop(sarif::serde_sarif().read(&SarifText(text.into())));
        drop(junit::xml().read(&JunitText(text.into())));
    }
});
