//! Contract and fault-injection proofs for [`KeptRunFake`].

use super::super::super::interface::KeptRunPort as _;
use super::super::super::types::{ScopeConfiguration, ScopeInputs, ScopeLanguage};
use super::super::contract::{check, check_retaining};
use super::KeptRunFake;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::CacheFailure;
use ryo_language::{FilePath, LanguageBuild, RootPath};
use ryo_relations::LanguageName;

#[test]
fn passes_contract_and_retaining_suite() {
    check(&KeptRunFake::new());
    check_retaining(&KeptRunFake::new());

    let config = ScopeConfiguration::from("default-parser");
    assert_eq!(config.as_ref(), "default-parser");
    assert_eq!(config.to_string(), "default-parser");
    let inputs = ScopeInputs {
        languages: vec![ScopeLanguage {
            name: LanguageName::from(String::from("rust")),
            build: LanguageBuild::from(String::from("0.2.0")),
            configuration: config,
        }],
        source_language: LanguageName::from(String::from("rust")),
        root: RootPath::from(String::from(".")),
        listed: vec![FilePath::from(String::from("src/lib.rs"))],
    };
    assert_eq!(inputs.languages.len(), 1_usize);
    assert_eq!(inputs.listed.len(), 1_usize);
}

#[test]
fn fault_injection_returns_configured_errors() {
    let lookup_err = KeptRunFake::failing_lookup(CacheError::Unidentified {
        reason: CacheFailure::from("missing binary"),
    });
    assert!(matches!(
        lookup_err.lookup(),
        Err(CacheError::Unidentified { .. })
    ));

    let keep_err = KeptRunFake::failing_keep(CacheError::Unidentified {
        reason: CacheFailure::from("cannot persist"),
    });
    let call = keep_err.lookup().expect("lookup succeeds");
    assert!(matches!(
        keep_err.keep(call, |_changes| {}),
        Err(CacheError::Unidentified { .. })
    ));
}
