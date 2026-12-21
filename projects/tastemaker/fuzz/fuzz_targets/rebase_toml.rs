#![no_main]

use libfuzzer_sys::fuzz_target;
use tastemaker_core::outbound::manifest::{
    factory, interface::ManifestPort, types::DefinitionText,
};
use tastemaker_values::domain::files::types::FileText;
use tastemaker_values::domain::paths::types::RepoPath;

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    let parser = factory::toml();
    let here = RepoPath(std::path::MAIN_SEPARATOR_STR.into());
    if let Ok(rebased) = parser.rebased(&FileText(text.into()), &here) {
        let source = DefinitionText(rebased.0);
        drop(parser.workspace_file(&source));
        drop(parser.package(&source));
    }
});
