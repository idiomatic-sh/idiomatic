//! Starlark host-language binding service implementing `QueryBindingServicePort`.

use crate::constants;
use crate::runtime::eval;
use ryo::query::{MultiFilePackSpec, QueryPackSpec};
use ryo_bindings::binding::validation;
use ryo_bindings::{
    BindingAdapterId, BindingError, BindingFileExtension, BindingLoadRequest,
    BindingMultiLoadRequest, QueryBindingServicePort,
};

/// Host-language binding service translating Starlark `.star` query scripts into Ryo SDK specs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StarlarkBindingService;

impl StarlarkBindingService {
    /// Construct a new Starlark query binding service.
    #[must_use = "use the returned StarlarkBindingService to load Starlark query packs"]
    pub const fn create() -> Self {
        Self
    }
}

impl QueryBindingServicePort for StarlarkBindingService {
    fn adapter_id(&self) -> BindingAdapterId {
        BindingAdapterId(Box::from(constants::ADAPTER_ID))
    }

    fn file_extension(&self) -> BindingFileExtension {
        BindingFileExtension(Box::from(constants::FILE_EXTENSION))
    }

    fn load_queries(&self, request: BindingLoadRequest) -> Result<QueryPackSpec, BindingError> {
        validation::validate_load_request(&request)?;
        eval::load_stage_one_pack(request)
    }

    fn load_multi_queries(
        &self,
        request: BindingMultiLoadRequest,
    ) -> Result<MultiFilePackSpec, BindingError> {
        validation::validate_multi_load_request(&request)?;
        eval::load_multi_pack(request)
    }
}
