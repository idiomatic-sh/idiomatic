//! project_input_factories: the compiler rejects this.
use instrumentation::Off;

fn main() {
    let _files = ryo_language::author::concepts::files::factory::new(Off);
    let _context =
        ryo_language::author::concepts::project_context::factory::new(Off);
    let _concrete =
        ryo_language::author::concepts::files::service::FilesService::new(Off);
}
