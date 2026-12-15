#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

mod program;
mod program_line;
mod program_text;
mod query_syntax;
mod query_tokens;
pub mod ryo_ql_syntax;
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
pub mod parse;
pub use parse::{interface::Parse, service::ParseService, types::*};
pub mod check;
pub use check::{
    errors::CheckError,
    interface::Check,
    service::{CheckEnv, CheckService},
    types::*,
};
mod binding;
mod checking;
mod conditions;
pub use conditions::{interface::Conditions, service::ConditionSitesService};
mod expanding;
mod linking;
mod observation_inputs;
pub use observation_inputs::{
    errors::ObservationInputsError, interface::ObservationInputs, service::ObservationInputsService,
};
mod operation_shapes;
mod remapping;
mod rooting;
mod validation;
pub use operation_shapes::types::ArgumentSlot;

pub use validation::{errors::ValidationError, interface::Validation, service::ValidationService};

#[cfg(test)]
mod cases;

pub use program::service::ProgramIdentityService;
pub use program_line::service::ProgramLineService;
pub use program_text::interface::ReadDocuments;
pub use program_text::service::ProgramTextService;
pub use query_syntax::service::QuerySyntaxService;
pub use query_tokens::service::QueryTokensService;
