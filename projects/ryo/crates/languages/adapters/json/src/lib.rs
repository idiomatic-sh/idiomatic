#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

pub use types::JsonPoint;

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::JsonWalk;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::jsonc_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Builds the concrete JSON walk wired with its parser and measuring kit.
fn build_walk<I>(
    instruments: I,
) -> JsonWalk<
    WalkPorts<
        impl SyntaxPort<I>,
        I,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
    I,
>
where
    I: Instruments,
{
    JsonWalk {
        views: FileViewService.opener(instruments.clone()),
        ports: WalkPorts {
            language: domain::language::factory::new(instruments.clone()),
            model: domain::model::service::ModelService::new(instruments.clone()),
            syntax: jsonc_parser(
                instruments.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
            ),
            instruments,
        },
    }
}

/// Bind the project use case for both linking and registration.
fn build_project<I>(instruments: I) -> ProjectContract<I, impl ryo_language::Files + Send + Sync>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ryo_language::author::concepts::files::factory::new(instruments),
    )
}

/// The JSON language, composed over its syntax port: what an edge links to read JSON and JSONC.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn linked<I>(instruments: I) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers the JSON language's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn register<I, R>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;
