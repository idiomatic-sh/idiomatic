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

use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::language::constants::{NAME, TYPESCRIPT_MANIFESTS};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::types::{Fact, ManifestPath};
use crate::domain::syntax::types::Stretch;
use crate::inbound::use_cases::project::use_case::{
    ManifestReaders, ProjectContract, ProjectPorts,
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::{
    EmbeddedReaders, WalkPorts, blocks_to_stretches, markup_of,
};
use crate::outbound::embedded::factory::{svelte, vue};
use crate::outbound::embedded::interface::EmbeddedPort as _;
use crate::outbound::manifest_reading::factory::{bun, npm, pnpm, tsconfig};
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::syntax::factory::oxc_parser;
use ryo_language::{
    ByteSlice, FilePath, FixedNamesError, Instruments, LanguageConnection, LanguageRegistration,
    ManifestFile, ManifestName, NameText, Recognition, Refused, SourcePath, ToolMessage,
};

/// Static composition of TypeScript's Vue and Svelte embedded-script host adapters.
#[derive(Clone, Copy, Debug, Default)]
struct TypeScriptEmbeddedReaders;

impl EmbeddedReaders for TypeScriptEmbeddedReaders {
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        let vue_adapter = vue();
        let svelte_adapter = svelte();
        if vue_adapter.claims(path) == Recognition::Reads
            || svelte_adapter.claims(path) == Recognition::Reads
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
        let vue_adapter = vue();
        if vue_adapter.claims(path) == Recognition::Reads {
            return Some(blocks_to_stretches(&vue_adapter.blocks(markup_of(source))));
        }
        let svelte_adapter = svelte();
        if svelte_adapter.claims(path) == Recognition::Reads {
            return Some(blocks_to_stretches(
                &svelte_adapter.blocks(markup_of(source)),
            ));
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

/// Builds the concrete TypeScript walk wired with Oxc, embedded adapters, notes codec, and kit.
fn build_walk<I>(
    instruments: I,
) -> TypeScriptWalk<
    WalkPorts<
        impl outbound::syntax::interface::SyntaxPort,
        TypeScriptEmbeddedReaders,
        impl outbound::notes::interface::NotesPort,
        I,
    >,
>
where
    I: Instruments,
{
    TypeScriptWalk {
        ports: WalkPorts {
            views: FileViewService.opener(instruments.clone()),
            syntax: oxc_parser(instruments.clone()),
            embedded: TypeScriptEmbeddedReaders,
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
pub fn linked<I>(instruments: I) -> Result<LanguageConnection, FixedNamesError>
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
        instruments: instruments,
    )
}

/// Registers the TypeScript language's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn register<I, R>(instruments: I, registrar: &mut R) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::TypeScriptManifests,
        instruments: instruments,
        register: registrar,
    )
}
