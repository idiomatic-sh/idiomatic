//! The connections of `workspace check`: it opens the stores the edge reads and writes and returns their
//! clients. This is the only I/O of the edge; the composition takes the clients it returns and only constructs.

/// Store settings and worker count for `workspace check`. Each adapter opens its own resources.
#[derive(Debug)]
pub(crate) struct WorkspaceCheckConnections {
    /// Where the project's store is, the build that writes it, and whether it is written.
    pub store: tastemaker_values::domain::settings::types::Store,
    /// The scheduler's worker count, also used to size workspace lint.
    pub workers: tastemaker_core::outbound::scheduler::types::WorkerCount,
}

/// Opens the stores and returns their clients: the store of the workspace nearest `start`, under `build`, written
/// unless `writing` says `-n/--dry-run`.
pub(crate) fn connect(
    store: &tastemaker_values::domain::files::types::DirectoryName,
    start: &tastemaker_values::domain::files::types::MachinePath,
    build: &tastemaker_values::domain::settings::types::Build,
    writing: tastemaker_values::domain::writing::types::Writing,
) -> WorkspaceCheckConnections {
    let start = std::path::Path::new(&*start.0);
    let workspace = start
        .ancestors()
        .find(|path| {
            path.join(tastemaker_values::domain::definitions::constants::WORKSPACE_FILE)
                .is_file()
        })
        .unwrap_or(start);
    let directory = workspace.join(&*store.0);
    WorkspaceCheckConnections {
        store: tastemaker_values::domain::settings::types::Store {
            directory: tastemaker_values::domain::files::types::MachinePath(
                directory.display().to_string().into(),
            ),
            build: build.clone(),
            writing,
        },
        workers: tastemaker_core::outbound::scheduler::types::WorkerCount(
            std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
        ),
    }
}
