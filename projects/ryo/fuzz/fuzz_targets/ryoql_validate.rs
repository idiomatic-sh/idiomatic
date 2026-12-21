#![no_main]

use libfuzzer_sys::fuzz_target;
use ryo::query::{
    LanguageBundle as _, LanguageRegistrations, QueryTextSchema, RyoQlQuery, ValidateRequest,
};

const MAX_FUZZ_BYTES: usize = 65_536;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_FUZZ_BYTES {
        return;
    }

    let Ok(source) = str::from_utf8(data) else {
        return;
    };
    let Ok(text) = RyoQlQuery::try_from(QueryTextSchema::from(source.to_owned())) else {
        return;
    };
    let validator = LanguageRegistrations::new().into_bundle().build_validator();
    drop(validator.validate(ValidateRequest {
        text,
        named: vec![],
        hosted: vec![],
        observations: vec![],
    }));
});
