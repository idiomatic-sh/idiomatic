#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

pub use types::TypescriptPoint;

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;

use crate::domain::catalogs::{interface::Catalogs as _, service::CatalogsService};
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::language::constants::{NAME, TYPESCRIPT_MANIFESTS};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::types::{Fact, ManifestPath};
use crate::domain::packages::{interface::Packages as _, service::PackagesService};
use crate::domain::syntax::types::Stretch;
use crate::inbound::use_cases::project::use_case::{
    ManifestReaders, ProjectContract, ProjectPorts,
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::{
    EmbeddedReaders, WalkPorts, blocks_to_stretches, markup_of,
};
use crate::outbound::embedded::factory::{svelte, vue};
use crate::outbound::embedded::interface::EmbeddedPort;
use crate::outbound::manifest_reading::factory::{bun, npm, pnpm, tsconfig};
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::syntax::factory::oxc_parser;
use domain::links::{interface::Links as _, service::LinksService};
use ryo_language::{
    ByteSlice, FilePath, FixedNamesError, Instruments, LanguageConnection, LanguageRegistration,
    ManifestFile, ManifestName, NameText, Recognition, Refused, SourcePath, ToolMessage,
};

/// Static composition of TypeScript's Vue and Svelte embedded-script host adapters.
struct TypeScriptEmbeddedReaders<V, S> {
    /// Script reader for Vue components.
    vue: V,
    /// Script reader for Svelte components.
    svelte: S,
}

impl<V: EmbeddedPort + 'static, S: EmbeddedPort + 'static> EmbeddedReaders
    for TypeScriptEmbeddedReaders<V, S>
{
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        if self.vue.claims(path) == Recognition::Reads
            || self.svelte.claims(path) == Recognition::Reads
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn stretches<'a>(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'a>,
    ) -> Option<Vec<Stretch<'a>>> {
        if self.vue.claims(path) == Recognition::Reads {
            return Some(match markup_of(source) {
                Ok(markup) => blocks_to_stretches(&self.vue.blocks(markup)),
                Err(_invalid_utf8) => Vec::new(),
            });
        }
        if self.svelte.claims(path) == Recognition::Reads {
            return Some(match markup_of(source) {
                Ok(markup) => blocks_to_stretches(&self.svelte.blocks(markup)),
                Err(_invalid_utf8) => Vec::new(),
            });
        }
        None
    }
}

/// Runs one manifest reader over `manifest` when its basename matches, recording facts or a deduplicated refusal.
fn read_with_adapter<A>(
    adapter: &A,
    file_name: Option<NameText<'_>>,
    manifest: &ManifestFile,
    facts: &mut Vec<Fact>,
    refused: &mut Vec<Refused>,
) where
    A: ManifestReadingPort,
{
    if !adapter
        .claims()
        .iter()
        .any(|name| Some(<&str>::from(*name)) == file_name.map(<&str>::from))
    {
        return;
    }
    match adapter.declared(manifest) {
        Ok(declared) => facts.push(Fact {
            manifest: ManifestPath(manifest.path.as_ref().to_owned().into()),
            about: adapter.about(manifest),
            declared,
        }),
        Err(error) => {
            if !refused.iter().any(|entry| entry.path == manifest.path) {
                refused.push(Refused {
                    path: manifest.path.clone(),
                    reason: ToolMessage::from(error.to_string()),
                });
            }
        }
    }
}

/// Static composition of TypeScript's four manifest readers (`npm`, `pnpm`, `bun`, `tsconfig`).
#[derive(Clone, Copy, Debug, Default)]
struct TypeScriptManifestReaders<I> {
    /// Measuring kit supplied by the linked provider.
    instruments: I,
}

impl<I: Instruments> ManifestReaders for TypeScriptManifestReaders<I> {
    fn manifests(&self) -> &'static [ManifestName] {
        TYPESCRIPT_MANIFESTS
    }

    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    ) {
        let npm_reader = npm(self.instruments.clone(), candidates.to_vec());
        let pnpm_reader = pnpm(self.instruments.clone(), candidates.to_vec());
        let bun_reader = bun(self.instruments.clone());
        let tsconfig_reader = tsconfig(self.instruments.clone());
        for manifest in manifests {
            let file_name = manifest
                .path
                .as_ref()
                .rsplit(SEPARATOR)
                .next()
                .map(NameText::from);
            read_with_adapter(&npm_reader, file_name, manifest, facts, refused);
            read_with_adapter(&pnpm_reader, file_name, manifest, facts, refused);
            read_with_adapter(&bun_reader, file_name, manifest, facts, refused);
            read_with_adapter(&tsconfig_reader, file_name, manifest, facts, refused);
        }
    }
}

/// Bind the two grammar passes to the same placement policy and worker kit.
fn numbered_fields<I>(instruments: I) -> impl domain::numbered_fields::interface::NumberedFields
where
    I: Instruments,
{
    let placing = domain::field_placing::service::FieldPlacingService;
    let holding =
        domain::field_holding::service::FieldHoldingService::new(instruments.clone(), placing);
    domain::numbered_fields::service::NumberedFieldsService::new(instruments, placing, holding)
}

/// Builds the concrete TypeScript walk wired with Oxc, embedded adapters, notes codec, and kit.
fn build_walk<I>(
    instruments: I,
) -> TypeScriptWalk<
    WalkPorts<
        impl outbound::syntax::interface::SyntaxPort<I>,
        impl EmbeddedReaders,
        impl outbound::notes::interface::NotesPort,
        I,
    >,
>
where
    I: Instruments,
{
    TypeScriptWalk {
        ports: WalkPorts {
            language: domain::language::service::LanguageService::new(instruments.clone()),
            views: FileViewService.opener(instruments.clone()),
            syntax: oxc_parser(
                instruments.clone(),
                domain::fields::service::FieldsService,
                numbered_fields(instruments.clone()),
                ryo_language::DecodedService,
            ),
            embedded: TypeScriptEmbeddedReaders {
                vue: vue(instruments.clone()),
                svelte: svelte(instruments.clone()),
            },
            notes: WalkNotes {
                facts: FactNotesService.extractor(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Builds the concrete TypeScript project reader wired with its manifest readers and notes codec.
fn build_project<I>(
    instruments: I,
) -> ProjectContract<TypeScriptManifestReaders<I>, impl outbound::notes::interface::NotesPort, I>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ProjectPorts {
            manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
            packages: PackagesService.assembler(instruments.clone()),
            catalogs: CatalogsService.resolver(instruments.clone()),
            links: LinksService.resolver(instruments.clone()),
            readers: TypeScriptManifestReaders {
                instruments: instruments.clone(),
            },
            notes: postcard(instruments),
        },
    )
}

/// The TypeScript language, composed over its ports: what an edge links to read TypeScript and JavaScript.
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
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers the TypeScript language's concrete walk and project reader with `registrar`.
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
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
