#![no_main]

use libfuzzer_sys::fuzz_target;
use tastemaker_core::outbound::manifest::{
    factory, interface::ManifestPort, types::DefinitionText,
};

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    drop(factory::toml().workspace_file(&DefinitionText(text.into())));
});
