//! Bind the shared language inputs to the recorder selected by the caller.
use crate::author::concepts::symbol_table::interface::{SymbolTable, TokenWordWorkers};
use crate::author::concepts::symbol_table::service::TokenWordsService;
use crate::author::concepts::{decoded, files, project_context, shapes};
use crate::author::interface::AuthorInputsServicePort;
use crate::project::interface::{ProjectEntryServicePort, ProjectUseCase};
use crate::walk::interface::WalkProviderServicePort;
use crate::{Decoded, FilesServicePort, ProjectContextServicePort, ShapesServicePort};
use crate::{
    Instruments, LinkedProject, NumberedWalk, ProjectInputsServicePort,
    WalkDependenciesServicePort, WalkFactoryServicePort, WalkSelection,
};
use ryo_tree::trees::interface::TreesServicePort;

/// Select one production input for a project or syntax worker.
pub fn new<I, P, W>(
    input: impl Into<WalkSelection<I, P, W>>,
) -> impl ProjectInputsServicePort<
    Registration = impl WalkDependenciesServicePort<I, Project = P, Worker = W>,
> + AuthorInputsServicePort
where
    I: Instruments,
{
    let WalkSelection {
        instruments: kit,
        project,
        worker,
    } = input.into();
    let registration = move |observer| {
        crate::walk::concepts::walk_dependencies::factory::new(observer, project, worker)
    };
    LanguageSelection {
        kit,
        project: move |recorder| {
            crate::project::concepts::inputs::factory::new(
                recorder,
                files::factory::new,
                project_context::factory::new,
                shapes::factory::new,
                registration,
            )
        },
    }
}

/// A single-use selection. Only the selected service takes the recorder.
struct LanguageSelection<I, F> {
    /// Recorder supplied by the composition root.
    kit: I,
    /// Defer the project graph until its caller selects it.
    project: F,
}

impl<I: Instruments, F> AuthorInputsServicePort for LanguageSelection<I, F> {
    fn decoded(self) -> impl Decoded + Send + Sync + 'static {
        decoded::factory::new(self.kit)
    }
}

impl<I, F, P> ProjectInputsServicePort for LanguageSelection<I, F>
where
    F: FnOnce(I) -> P,
    P: ProjectInputsServicePort,
{
    type Registration = P::Registration;
    fn registration(self) -> Self::Registration {
        (self.project)(self.kit).registration()
    }

    fn files(self) -> impl FilesServicePort + Send + Sync + 'static {
        (self.project)(self.kit).files()
    }

    fn context(self) -> impl ProjectContextServicePort + Send + Sync + 'static {
        (self.project)(self.kit).context()
    }

    fn shapes(self) -> impl ShapesServicePort + Send + Sync + 'static {
        (self.project)(self.kit).shapes()
    }
}

impl<P: ProjectUseCase, I: Instruments, D> LinkedProject<P, I, D> {
    /// Bind the selected provider's writer to this linked project's recorder.
    /// Both borrows point into `self`, so bind them only after the demand check.
    /// Storing the collector at link time would make the project self-referential.
    pub(crate) fn entry_collector(&self) -> impl ProjectEntryServicePort + '_ {
        crate::project::factory::new(&self.dispatcher.instruments, self.project.entry_source())
    }
}

impl<W, I, D, S: SymbolTable, Trees> TokenWordWorkers for NumberedWalk<W, I, D, S, Trees>
where
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    type Collector<'a>
        = TokenWordsService<'a, S, I>
    where
        Self: 'a;
}
