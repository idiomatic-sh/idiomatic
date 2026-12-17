//! Bind the shared language inputs to the recorder selected by the caller.
use crate::author::concepts::symbol_table::interface::{SymbolTable, TokenWordWorkers};
use crate::author::concepts::symbol_table::service::TokenWordsService;
use crate::author::concepts::{decoded, files, project_context, shapes};
use crate::project::interface::{ProjectEntryServicePort, ProjectUseCase};
use crate::walk::concepts::numbered::schema::FixedVocabulary;
use crate::walk::interface::{AuthorServicePort as _, WalkProviderServicePort};
use crate::{CheckedNames, Dictionaries};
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
>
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
    crate::project::concepts::inputs::factory::new(
        kit,
        files::factory::new,
        project_context::factory::new,
        |kit| {
            shapes::factory::new(
                kit.clone(),
                crate::author::concepts::keys::factory::new(kit),
            )
        },
        decoded::factory::new,
        registration,
    )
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

impl<I, D> From<(&D, &I, CheckedNames<'_>)> for FixedVocabulary
where
    I: Instruments,
    D: Dictionaries<Instruments = I>,
{
    fn from((words, kit, names): (&D, &I, CheckedNames<'_>)) -> Self {
        Self(crate::author::factory::new(words, kit).freeze(names))
    }
}
