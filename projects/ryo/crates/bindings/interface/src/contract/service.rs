//! Shared contract verification methods executed against any `QueryBindingServicePort`.

use super::constants::{
    BLANK_RULE_NAME, EMPTY_SOURCE, SAMPLE_MODULE_PATH, SAMPLE_PARAM_KEY, SAMPLE_RULE_NAME,
};
use super::types::BindingContractVerifier;
use crate::binding::errors::BindingError;
use crate::binding::interface::QueryBindingServicePort;
use crate::binding::types::{
    BindingLoadRequest, BindingModule, BindingModulePath, BindingMultiLoadRequest, BindingParam,
    BindingParamInt, BindingParamKey, BindingParamValue, BindingRuleEntry, BindingSourceText,
};
use ryo::query::SdkRuleName;

/// Construct a minimal entry with typed rule name and module path for refusal checks.
fn stub_entry(rule_name: SdkRuleName, path: BindingModulePath) -> BindingRuleEntry {
    BindingRuleEntry {
        rule_name,
        entry_module: BindingModule {
            path,
            source: BindingSourceText(Box::from(EMPTY_SOURCE)),
        },
        params: Vec::new(),
    }
}

impl<'a, B> BindingContractVerifier<'a, B>
where
    B: QueryBindingServicePort,
{
    /// Bind a borrowed `QueryBindingServicePort` adapter for contract verification.
    #[must_use = "call verify() to execute binding contract checks"]
    pub const fn new(binding: &'a B) -> Self {
        Self { binding }
    }

    /// Execute metadata and input-refusal checks against the bound adapter.
    ///
    /// # Errors
    /// Returns [`BindingError`] if the adapter violates identity or input-refusal contracts.
    pub fn verify(&self) -> Result<(), BindingError> {
        let adapter_id = self.binding.adapter_id();
        if adapter_id.0.trim().is_empty() {
            return Err(BindingError::BlankRuleName);
        }
        let ext = self.binding.file_extension();
        if ext.0.trim().is_empty() || !ext.0.starts_with('.') {
            return Err(BindingError::BlankModulePath);
        }
        if self
            .binding
            .load_queries(BindingLoadRequest {
                entries: Vec::new(),
                libraries: Vec::new(),
                settings: Vec::new(),
            })
            .err()
            != Some(BindingError::EmptyEntries)
        {
            return Err(BindingError::EmptyEntries);
        }
        if self
            .binding
            .load_multi_queries(BindingMultiLoadRequest {
                entries: Vec::new(),
                libraries: Vec::new(),
                hosted_specs: Vec::new(),
            })
            .err()
            != Some(BindingError::EmptyEntries)
        {
            return Err(BindingError::EmptyEntries);
        }
        if self
            .binding
            .load_queries(BindingLoadRequest {
                entries: vec![stub_entry(
                    SdkRuleName(String::from(BLANK_RULE_NAME)),
                    BindingModulePath(Box::from(SAMPLE_MODULE_PATH)),
                )],
                libraries: Vec::new(),
                settings: Vec::new(),
            })
            .err()
            != Some(BindingError::BlankRuleName)
        {
            return Err(BindingError::BlankRuleName);
        }
        let mut dup_param_entry = stub_entry(
            SdkRuleName(String::from(SAMPLE_RULE_NAME)),
            BindingModulePath(Box::from(SAMPLE_MODULE_PATH)),
        );
        dup_param_entry.params = vec![
            BindingParam {
                key: BindingParamKey(Box::from(SAMPLE_PARAM_KEY)),
                value: BindingParamValue::Number(BindingParamInt(1_i64)),
            },
            BindingParam {
                key: BindingParamKey(Box::from(SAMPLE_PARAM_KEY)),
                value: BindingParamValue::Number(BindingParamInt(2_i64)),
            },
        ];
        if self
            .binding
            .load_queries(BindingLoadRequest {
                entries: vec![dup_param_entry],
                libraries: Vec::new(),
                settings: Vec::new(),
            })
            .err()
            != Some(BindingError::DuplicateParamKey)
        {
            return Err(BindingError::DuplicateParamKey);
        }
        Ok(())
    }
}
