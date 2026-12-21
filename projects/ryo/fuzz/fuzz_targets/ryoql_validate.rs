#![no_main]

use libfuzzer_sys::fuzz_target;
use ryo::query::{
    LanguageBundle as _, LanguageRegistrations, QueryTextSchema, RyoQlQuery, ValidateRequest,
};

fuzz_target!(|data: &[u8]| {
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
