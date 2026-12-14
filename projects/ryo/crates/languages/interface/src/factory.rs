//! Bind the shared language inputs to the recorder selected by the caller.

use crate::author::concepts::symbol_table::interface::{SymbolTable, TokenWordWorkers};
use crate::author::concepts::symbol_table::service::TokenWordsService;
use crate::author::concepts::{files, project_context};
use crate::project::concepts::inputs::interface::ProjectInputsServicePort;
use crate::walk::interface::WalkProviderServicePort;
use crate::{Instruments, NumberedWalk, WalkFactoryServicePort};

/// Select one production project input. Each provider accepts its two inputs independently.
pub fn new<I>(kit: I) -> impl ProjectInputsServicePort
where
    I: Instruments,
{
    crate::project::factory::new(kit, files::factory::new, project_context::factory::new)
}

impl<W, I, D, S: SymbolTable> TokenWordWorkers for NumberedWalk<W, I, D, S>
where
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    type Collector<'a>
        = TokenWordsService<'a, S, I>
    where
        Self: 'a;
}
