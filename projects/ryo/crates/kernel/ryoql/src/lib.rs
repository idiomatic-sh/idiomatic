#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]
pub use check::{
    errors::CheckError,
    interface::Check,
    service::{CheckEnv, CheckService},
    types::*,
};
pub use conditions::{interface::Conditions, service::ConditionSitesService};
pub use observation_inputs::{
    errors::ObservationInputsError, interface::ObservationInputs, service::ObservationInputsService,
};
pub use operation_shapes::types::ArgumentSlot;
pub use parse::types::*;
pub use program::service::ProgramIdentityService;
pub use program_line::service::ProgramLineService;
pub use program_text::interface::ReadDocuments;
pub use program_text::service::ProgramTextService;
pub use query_syntax::service::QuerySyntaxService;
pub use query_tokens::service::QueryTokensService;
pub use ryo_ql_syntax::errors::QueryBundleError;
pub use ryo_ql_syntax::{
    errors::SyntaxError,
    interface::Syntax,
    service::{
        RyoQlSyntaxEnv, RyoQlSyntaxService, query_module_catalog_try_new,
        query_module_source_try_new, with_modules,
    },
    types::*,
};
pub use validation::{errors::ValidationError, interface::Validation, service::ValidationService};

mod binding;
pub mod check;
mod checking;
mod conditions;
mod expanding;
pub mod factory;
mod linking;
mod observation_inputs;
mod operation_shapes;
pub mod parse;
mod program;
mod program_line;
mod program_text;
mod query_syntax;
mod query_tokens;
mod remapping;
mod rooting;
pub mod ryo_ql_syntax;
mod validation;

#[cfg(test)]
mod cases;
