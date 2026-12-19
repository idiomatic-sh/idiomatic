//! Language providers cannot name or construct the private project input implementations.
use instrumentation::Off;

macro_rules! construct {
    ($($entry:path),+ $(,)?) => {
        $(let _ = $entry(Off);)+
    };
}

fn main() {
    construct!(
        ryo_language::author::concepts::files::service::FilesService::new,
        ryo_language::author::concepts::project_context::service::ProjectContextService::new,
    );
}
