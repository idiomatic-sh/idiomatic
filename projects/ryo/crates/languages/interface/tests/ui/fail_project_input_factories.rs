//! None of the project input constructors is accessible to a language provider.
use instrumentation::Off;

macro_rules! construct {
    ($($entry:path),+ $(,)?) => {
        $(let _ = $entry(Off);)+
    };
}

fn main() {
    construct!(
        ryo_language::author::concepts::files::factory::new,
        ryo_language::author::concepts::project_context::factory::new,
        ryo_language::author::concepts::files::service::FilesService::new,
    );
}
