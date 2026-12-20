//! Private Ruff traversals sharing the selected parser policies.
use super::types::WalkInput;
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model_view::types::{Built, PythonScratch};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::WalkedAst;
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::settings::Settings;
use ryo_language::author::types::ValidatedSource;
use ryo_language::connection::types::WalkRequest;
use ryo_language::{Instruments, TreeReadServicePort as TreeRead};

pub(super) mod annotation;
pub(super) mod declaration;
pub(super) mod embedded;
pub(super) mod future;
pub(super) mod lexical;
pub(super) mod options;
pub(super) mod scopes;
pub(super) mod walk;
pub(super) mod writer;

/// Mutable per-file scratch and semantic progress held by the top-level Ruff pass reader.
pub(super) struct ModulePassState<'a> {
    /// Reused parser storage.
    pub(super) scratch: &'a mut PythonScratch,
    /// File-local semantic progress across embedded rounds.
    pub(super) built: &'a mut Built,
}

/// All traversals borrow a single configured worker and the current engine destination.
pub(super) struct RuffReader<'a, S, T, H, State = ModulePassState<'a>> {
    /// Worker configuration shared across traversals.
    pub(super) config: &'a S,
    /// Annotation selector chosen by the worker.
    pub(super) annotations: &'a H,
    /// Engine output for this file.
    pub(super) builder: &'a mut T,
    /// Pass-specific mutable state (`ModulePassState` at the root, `WalkState` while writing).
    pub(super) state: State,
}

impl<S, T, H, State> RuffReader<'_, S, T, H, State> {
    /// Binds tree-writing traversal `state` onto this pass reader, reborrowing `builder`.
    pub(super) fn with_write_state<NewState>(
        &mut self,
        state: NewState,
    ) -> RuffReader<'_, S, T, H, NewState> {
        RuffReader {
            config: self.config,
            annotations: self.annotations,
            builder: &mut *self.builder,
            state,
        }
    }
}

/// Parser settings and instrumentation shared across all passes on a file.
#[derive(Debug)]
pub(super) struct RuffPasses<I, N, G> {
    /// Field projection shared by module and embedded walkers.
    pub(super) node_fields: N,
    /// Node operations selected at provider composition.
    pub(super) nodes: G,
    /// The instrument kit supplied by the language composition root.
    pub(super) instruments: I,
    /// The settings the factory injects: the target version the parser reads under.
    pub(super) settings: Settings,
}

/// Select an individual traversal with the worker's retained settings.
pub(super) trait Traversals {
    /// Borrow one registered configuration for the current tree writer.
    type Pass<'a, T, H>
    where
        Self: 'a,
        T: 'a,
        H: 'a;
}

/// Translate the incoming request and execute the selected native passes.
pub(super) trait ModuleEntryServicePort {
    /// Parse one complete module and its embedded annotations.
    fn parse(&mut self, request: &WalkRequest<'_>) -> WalkedAst;
}

impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> ModuleEntryServicePort for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn parse(&mut self, request: &WalkRequest<'_>) -> WalkedAst {
        self.walked(&WalkInput {
            text: ValidatedSource::from(request.source),
            source_kind: PythonSourceKind::from(request.path),
            emit_fields: request.fields,
        })
    }
}

impl<'a, I, N, G, T, H>
    From<(
        &'a RuffPasses<I, N, G>,
        &'a H,
        &'a mut T,
        &'a mut PythonScratch,
        &'a mut Built,
    )> for RuffReader<'a, RuffPasses<I, N, G>, T, H>
{
    fn from(
        (config, annotations, builder, scratch, built): (
            &'a RuffPasses<I, N, G>,
            &'a H,
            &'a mut T,
            &'a mut PythonScratch,
            &'a mut Built,
        ),
    ) -> Self {
        Self {
            config,
            annotations,
            builder,
            state: ModulePassState { scratch, built },
        }
    }
}
