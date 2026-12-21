#![no_main]

use libfuzzer_sys::fuzz_target;
use tastemaker_core::outbound::manifest::{
    factory, interface::ManifestPort, types::DefinitionText,
};
use tastemaker_values::domain::packages::types::DefinitionKind;

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    let parser = factory::toml();
    let source = DefinitionText(text.into());
    for kind in [
        DefinitionKind::Rule,
        DefinitionKind::Spec,
        DefinitionKind::Template,
    ] {
        drop(parser.definition(kind, &source));
    }
});
