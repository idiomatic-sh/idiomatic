//! The command tree: `<resource> <command>`, one module per resource, and what the
//! command line itself answers: help, the version, usage errors, `--no-color` and a panic.

pub(crate) mod query;

/// The arguments handed to the runner, including the program name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine(pub Vec<std::ffi::OsString>);

/// The command line: a resource, then a command.
#[derive(clap::Parser)]
#[command(name = "ryo", version, about)]
#[command(propagate_version = true, after_help = SUPPORT, arg = no_color())]
struct Cli {
    /// The project's directory, where the command reads: this directory only, no ancestor is searched [default: the current directory].
    #[arg(long, global = true)]
    root: Option<String>,
    /// `--format` and its spellings: how the answer is printed.
    #[command(flatten)]
    output: crate::output::FormatSwitch,
    /// The resource the command line names, with its command.
    #[command(subcommand)]
    resource: Resource,
}

/// The resources.
#[derive(clap::Subcommand)]
enum Resource {
    /// RyoQL queries: check one, or run it over a repository.
    #[command(subcommand)]
    Query(query::QueryCommand),
}

/// The command tree, which the generated command-line contract test walks.
#[must_use = "inspect or parse arguments against the returned clap::Command"]
pub fn command() -> clap::Command {
    // The format is the command line's, taken anywhere on it.
    ["format", "json", "quiet"]
        .into_iter()
        .fold(<Cli as clap::CommandFactory>::command(), |tree, id| {
            tree.mut_arg(id, |argument| argument.global(true))
        })
}

/// Builds the command edge using the already-linked language set's declared skips.
#[must_use = "pass Edge to the dispatched resource command"]
pub(crate) fn edge_at(
    start: ryo_language::RootPath,
    machine: ryo_query::WorkerCount,
    languages: &ryo_language::Languages,
    render: Box<dyn crate::output::render::interface::Render>,
) -> crate::edge::Edge {
    let skipped: Vec<ryo_language::FilePath> = languages
        .skipped()
        .into_keys()
        .map(|key| ryo_language::FilePath::from(String::from(<&'static str>::from(key))))
        .collect();
    crate::edge::Edge {
        start,
        skipped: ryo_query::SkippedDirectories(skipped),
        render,
        machine,
    }
}

/// Parses `arguments`, composes the requested command with `kit`, prints its answer in the chosen
/// format, and returns the process exit code (`0` success, `1` failure, `2` error).
///
/// A panic inside command execution is caught, reported on stderr with issue-filing instructions,
/// and turned into exit code `2` after settling the run's progress line.
pub fn run<I>(
    here: ryo_language::RootPath,
    machine: ryo_query::WorkerCount,
    arguments: CommandLine,
    kit: I,
) -> std::process::ExitCode
where
    I: instrumentation::Instruments,
{
    report_panics();
    let slot = crate::output::progress::ProgressSlot::default();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_from(arguments, here, machine, kit, slot.clone())
    }))
    .unwrap_or(crate::outcome::Outcome::Error);
    slot.settle();
    std::process::ExitCode::from(outcome)
}

/// Dispatches the parsed command after composing the run's render and language connections.
fn run_from<I>(
    arguments: CommandLine,
    here: ryo_language::RootPath,
    machine: ryo_query::WorkerCount,
    kit: I,
    slot: crate::output::progress::ProgressSlot,
) -> crate::outcome::Outcome
where
    I: instrumentation::Instruments,
{
    color(&arguments.0);
    let matches = match command().try_get_matches_from(arguments.0) {
        Ok(matches) => matches,
        Err(error) => return usage(&error),
    };
    let cli = match <Cli as clap::FromArgMatches>::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(error) => return usage(&error),
    };
    let render = crate::output::render::factory::render(cli.output.format(), slot);
    let shown = render.progress_shown();
    crate::output::progress::with_progress(shown, || {
        let registered = match crate::languages::connections(&kit) {
            Ok(set) => set,
            Err(error) => {
                return crate::output::fail(
                    render.as_ref(),
                    &error,
                    crate::outcome::Outcome::Error,
                );
            }
        };
        let start = cli.root.map_or(here, ryo_language::RootPath::from);
        let languages = registered.languages();
        let edge = edge_at(start, machine, &languages, render);
        match cli.resource {
            Resource::Query(subcommand) => query::run(subcommand, &edge, &registered, kit),
        }
    })
}

/// Where to report a problem, printed under the top-level help.
const SUPPORT: &str = concat!(
    "Report a problem: ",
    env!("CARGO_PKG_REPOSITORY"),
    "/issues"
);

/// `--no-color`, which every command takes: no styles, wherever the output goes.
#[must_use = "register the global --no-color arg on the clap command"]
fn no_color() -> clap::Arg {
    clap::Arg::new("no-color")
        .long("no-color")
        .global(true)
        .action(clap::ArgAction::SetTrue)
        .help("Print no styles, wherever the output goes, as `NO_COLOR` does")
}

/// Drops every style before anything is written when `arguments` hold `--no-color`
/// before any `--`: clap prints help and usage errors before the switch is parsed.
fn color(arguments: &[std::ffi::OsString]) {
    if arguments
        .iter()
        .take_while(|argument| *argument != "--")
        .any(|argument| argument == "--no-color")
    {
        anstream::ColorChoice::Never.write_global();
    }
}

/// Replaces Rust's panic message with what happened, where, and where to report it, on
/// stderr; the command then ends as [`crate::outcome::Outcome::Error`], never with Rust's 101.
fn report_panics() {
    std::panic::set_hook(Box::new(crate::output::panicked));
}

/// Prints clap's own answer, help, the version or a usage error, on the stream clap
/// chooses, and ends as clap does: help and the version as [`crate::outcome::Outcome::Success`], a usage
/// error as [`crate::outcome::Outcome::Error`]. A reader that closed the pipe does not make help fail.
fn usage(error: &clap::Error) -> crate::outcome::Outcome {
    let outcome = if error.use_stderr() {
        crate::outcome::Outcome::Error
    } else {
        crate::outcome::Outcome::Success
    };
    match error.print() {
        Err(failed) if failed.kind() != std::io::ErrorKind::BrokenPipe => {
            crate::outcome::Outcome::Error
        }
        Ok(()) | Err(_) => outcome,
    }
}
