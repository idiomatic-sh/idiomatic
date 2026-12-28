//! Zero-copy `SyntaxTreeServicePort` implementation over `ruff_python_parser::Parsed<Mod>`.

mod lexical;
mod reader;

use self::lexical::RuffLexicalFile;
use self::reader::RuffTreeReader;
use super::constants::{EMPTY_SOURCE, STUB_EXTENSION};
use super::passes::dismantle::GuardedParsedMod;
use super::passes::{annotations, facts};
use super::schemas;
use super::types::{
    ManifestDiagnostic, ManifestFileKind, RuffTreeInput, RuffTreeStorage, RuffViewSpec, SourceText,
};
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, Flag, Instruments, NameText, Offset, PointName, SyntaxAcceptance};
use std::borrow::Cow;

/// Exclusive measurement points owned by `ruff_tree`.
pub(super) enum TreePoint {
    /// Allocate worker-local scratch.
    Storage,
    /// Parse module via `ruff_python_parser::parse_unchecked`.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily build unified `ruff_python_semantic::SemanticModel` tables for the file.
    Semantic,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            TreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TreePoint::Semantic => {
                concat!(module_path!(), stringify!(.), stringify!(semantic)).into()
            }
        }
    }
}

/// Internal view-binding contract mapping `SyntaxTreeRuffTreeAdapter` to its borrowed tree view.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Bind one parsed module into the adapter's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&'ast self, spec: RuffViewSpec<'ast>) -> Self::View<'ast>;
}

/// Zero-shadow-tree Python syntax-tree adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeRuffTreeAdapter<I, G> {
    /// Target Python version and parser settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
}

impl<I: Instruments, G> SyntaxTreeRuffTreeAdapter<I, G> {
    /// Bind the adapter to Python settings, instruments, and field-code service.
    pub(super) const fn new(settings: Settings, instruments: I, nodes: G) -> Self {
        Self {
            settings,
            instruments,
            nodes,
        }
    }
}

impl<I, G> SyntaxTreeOutboundPort for SyntaxTreeRuffTreeAdapter<I, G>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    type Storage = RuffTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RuffTreeSessionService<'a, I, G, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TreePoint::Storage.into(), RuffTreeStorage::new)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        let tag = self.settings.target_version().identity_tag();
        let mut identity = String::with_capacity(24_usize + tag.len());
        identity.push_str("python:ruff_tree:target=");
        identity.push_str(tag);
        identity
    }
}

/// Bound per-worker session lending one borrowed `RuffTreeReader` per Python file.
pub(super) struct RuffTreeSessionService<'a, I, G, C> {
    /// Owning adapter with settings, instruments, and field-code service.
    adapter: &'a SyntaxTreeRuffTreeAdapter<I, G>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable scratch retained across files.
    storage: &'a mut RuffTreeStorage,
}

impl<'a, I, G, C>
    From<(
        &'a SyntaxTreeRuffTreeAdapter<I, G>,
        &'a mut C,
        &'a mut RuffTreeStorage,
    )> for RuffTreeSessionService<'a, I, G, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeRuffTreeAdapter<I, G>,
            &'a mut C,
            &'a mut RuffTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<I, G> SyntaxTreeViewServicePort for SyntaxTreeRuffTreeAdapter<I, G>
where
    I: Instruments,
    G: NodeServicePort,
{
    type View<'ast>
        = RuffTreeReader<'ast, I>
    where
        Self: 'ast;

    fn view<'ast>(&'ast self, spec: RuffViewSpec<'ast>) -> Self::View<'ast> {
        Self::View::from(RuffTreeInput {
            parsed: spec.parsed,
            annotations: spec.annotations,
            source: spec.source,
            source_len: spec.source_len,
            source_type: spec.source_type,
            target_version: spec.target_version,
            manifest_error: spec.manifest_error,
            nodes: &self.nodes,
            instruments: &self.instruments,
            storage: spec.storage,
        })
    }
}

impl<I, G, C> RuffTreeSessionService<'_, I, G, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    /// Walk a `pyproject.toml` manifest file with PEP 621 validation diagnostics.
    fn open_manifest(
        &mut self,
        text: &str,
        source_len: Offset,
        target_version: ruff_python_ast::PythonVersion,
        options: ruff_python_parser::ParseOptions,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let manifest_error = schemas::validate_pyproject(SourceText(text));
        let parsed =
            GuardedParsedMod::new(ruff_python_parser::parse_unchecked(EMPTY_SOURCE, options));
        let empty_annotations = annotations::empty();
        let tree = self.adapter.view(RuffViewSpec {
            parsed: parsed.parsed()?,
            annotations: &empty_annotations,
            source: SourceText(text),
            source_len,
            source_type: ruff_python_ast::PySourceType::Python,
            target_version,
            manifest_error,
            storage: &mut *self.storage,
        });
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl<I, G, C> SyntaxTreeSessionServicePort for RuffTreeSessionService<'_, I, G, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        self.storage.reset_for_file();
        let kit = &self.adapter.instruments;
        let bytes = <&[u8]>::from(source);
        let source_len = match u32::try_from(bytes.len()) {
            Ok(len) => Offset::from(len),
            Err(err) => {
                debug_assert!(
                    !err.to_string().is_empty(),
                    "integer conversion error must carry a diagnostic"
                );
                return Err(WalkError::Library);
            }
        };
        let text = schemas::readable(source);
        let utf8_valid = if matches!(text, Cow::Borrowed(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let target_version = schemas::python_version(self.adapter.settings);
        let options = schemas::parse_options(file, self.adapter.settings);
        if schemas::classify_manifest_file(file) == ManifestFileKind::PyProject {
            return self.open_manifest(text.as_ref(), source_len, target_version, options);
        }
        let parsed = GuardedParsedMod::new(kit.measure(TreePoint::Parse.into(), || {
            ruff_python_parser::parse_unchecked(&text, options)
        }));
        let parsed_ref = parsed.parsed()?;
        for err in parsed_ref.errors() {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(err.location.start().to_u32()),
                end: Offset::from(err.location.end().to_u32()),
            });
        }
        for err in parsed_ref.unsupported_syntax_errors() {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(err.range.start().to_u32()),
                end: Offset::from(err.range.end().to_u32()),
            });
        }
        if utf8_valid == Flag::Lowered {
            return Ok(SyntaxAcceptance::Rejected);
        }
        if !parsed_ref.errors().is_empty() {
            let lexical_file = RuffLexicalFile::new(
                parsed_ref.tokens(),
                SourceText(text.as_ref()),
                source_len,
                kit,
            );
            C::LexicalWalk::from((&mut *self.consumer, &lexical_file)).run()?;
            return Ok(SyntaxAcceptance::Rejected);
        }
        let (source_type, string_annotations) = collect_file_annotations(
            file,
            parsed_ref.tokens(),
            parsed_ref.syntax(),
            SourceText(text.as_ref()),
        );
        let tree = self.adapter.view(RuffViewSpec {
            parsed: parsed_ref,
            annotations: &string_annotations,
            source: SourceText(text.as_ref()),
            source_len,
            source_type,
            target_version,
            manifest_error: ManifestDiagnostic::Valid,
            storage: &mut *self.storage,
        });
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Resolve Python source dialect and collect PEP 484 stringized annotations only when string tokens exist.
fn collect_file_annotations(
    file: NameText<'_>,
    tokens: &[ruff_python_ast::token::Token],
    module: &ruff_python_ast::Mod,
    source: SourceText<'_>,
) -> (
    ruff_python_ast::PySourceType,
    super::types::StringAnnotations,
) {
    let has_string = tokens
        .iter()
        .any(|tok| tok.kind() == ruff_python_ast::token::TokenKind::String);
    if file.0.ends_with(STUB_EXTENSION) {
        (
            ruff_python_ast::PySourceType::Stub,
            if has_string {
                annotations::collect_stub_annotations(module, source)
            } else {
                annotations::empty()
            },
        )
    } else {
        (
            ruff_python_ast::PySourceType::Python,
            if has_string {
                annotations::collect_module_annotations(module, source)
            } else {
                annotations::empty()
            },
        )
    }
}
