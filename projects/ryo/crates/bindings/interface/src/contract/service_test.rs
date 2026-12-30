//! Unit proof exercising `check_binding_contract` against a minimal compliant adapter.

use super::connections;
use crate::binding::errors::BindingError;
use crate::binding::interface::QueryBindingServicePort;
use crate::binding::types::{
    BindingAdapterId, BindingFileExtension, BindingLoadRequest, BindingMultiLoadRequest,
};
use crate::binding::validation;
use ryo::query::{MultiFilePackSpec, QueryPackSpec};

struct StubBinding;

impl QueryBindingServicePort for StubBinding {
    fn adapter_id(&self) -> BindingAdapterId {
        BindingAdapterId(Box::from("stub"))
    }

    fn file_extension(&self) -> BindingFileExtension {
        BindingFileExtension(Box::from(".stub"))
    }

    fn load_queries(&self, request: BindingLoadRequest) -> Result<QueryPackSpec, BindingError> {
        validation::validate_load_request(&request)?;
        Ok(QueryPackSpec {
            pack_rules: Vec::new(),
            pack_settings: request.settings,
        })
    }

    fn load_multi_queries(
        &self,
        request: BindingMultiLoadRequest,
    ) -> Result<MultiFilePackSpec, BindingError> {
        validation::validate_multi_load_request(&request)?;
        Ok(MultiFilePackSpec {
            multi_rules: Vec::new(),
            hosted_specs: request.hosted_specs,
        })
    }
}

#[test]
fn check_binding_contract_accepts_compliant_adapter() {
    assert_eq!(connections::check_binding_contract(&StubBinding), Ok(()));
}
