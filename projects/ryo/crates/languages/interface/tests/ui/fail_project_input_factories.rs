//! project_input_factories: the compiler rejects this.

fn main() {
    let _files = ryo_language::author::concepts::files::factory::new(instrumentation::Off);
    let _context =
        ryo_language::author::concepts::project_context::factory::new(instrumentation::Off);
    let _concrete =
        ryo_language::author::concepts::files::service::FilesService::new(instrumentation::Off);
}
