//! The command tree: `<resource> <command>`, one module per resource, and what the
//! command line itself answers: help, the version, usage errors, `--no-color` and a panic.

use crate::output::{PresentationServicePort as _, render::interface::Render as _};
use ryo_language::ProjectInputsServicePort as _;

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

/// Process-level CLI runner holding startup environment settings and injected instrumentation kit.
#[derive(Clone, Debug)]
pub struct CliRunner<I> {
    /// Current working directory captured at process startup.
    here: ryo_language::RootPath,
    /// Machine worker count captured at process startup.
    machine: ryo_query::WorkerCount,
    /// Injected instrumentation kit for runs executed by this runner.
    kit: I,
}

impl<I> CliRunner<I> {
    /// Constructs a CLI runner from startup environment settings (`here`, `machine`) and
    /// instrumentation `kit`.
    #[must_use = "invoke run() on CliRunner"]
    pub fn new(here: ryo_language::RootPath, machine: ryo_query::WorkerCount, kit: I) -> Self {
        Self { here, machine, kit }
    }
}

impl<I: instrumentation::Instruments> CliRunner<I> {
    /// Parses `arguments`, composes the requested command with the runner's `kit`, prints its
    /// answer in the chosen format, and returns the process exit code (`0` success, `1` failure,
    /// `2` error).
    ///
    /// A panic inside command execution is caught, reported on stderr with issue-filing
    /// instructions, and turned into exit code `2` after settling the run's progress line.
    #[must_use = "return the process ExitCode to the caller"]
    pub fn run(&self, arguments: CommandLine) -> std::process::ExitCode {
        self.dispatch(
            arguments,
            crate::output::render::types::Destination::Console,
        )
    }

    /// Return the answer bytes and exit status without touching process stdout or opening
    /// a pager. Progress and diagnostics still use stderr. The full answer is held in memory.
    #[must_use = "inspect the command status and answer"]
    pub fn run_captured(&self, arguments: CommandLine) -> (std::process::ExitCode, Vec<u8>) {
        let output = crate::output::render::types::Held::default();
        let status = self.dispatch(
            arguments,
            crate::output::render::types::Destination::Captured(output.clone()),
        );
        (status, output.take())
    }

    /// Use the same parsing, composition and panic boundary for both destinations.
    fn dispatch(
        &self,
        arguments: CommandLine,
        destination: crate::output::render::types::Destination,
    ) -> std::process::ExitCode {
        report_panics();
        let slot = crate::output::progress::ProgressSlot::default();
        let runner = Self {
            here: self.here.clone(),
            machine: self.machine,
            kit: self.kit.clone(),
        };
        let run_slot = slot.clone();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            runner.execute(arguments, run_slot, destination)
        }))
        .unwrap_or(crate::outcome::Outcome::Error);
        slot.settle();
        std::process::ExitCode::from(outcome)
    }

    /// Parses `arguments`, connects linked languages, builds the process [`crate::edge::Edge`],
    /// and dispatches the chosen resource command.
    fn execute(
        self,
        arguments: CommandLine,
        slot: crate::output::progress::ProgressSlot,
        destination: crate::output::render::types::Destination,
    ) -> crate::outcome::Outcome {
        let Self { here, machine, kit } = self;
        color(&arguments.0);
        let matches = match command().try_get_matches_from(arguments.0) {
            Ok(matches) => matches,
            Err(error) => return usage(&error),
        };
        let cli = match <Cli as clap::FromArgMatches>::from_arg_matches(&matches) {
            Ok(cli) => cli,
            Err(error) => return usage(&error),
        };
        let render = crate::output::render::factory::render(
            cli.output.format(),
            slot,
            destination,
            kit.clone(),
        );
        let shown = render.progress_shown();
        crate::output::progress::with_progress(shown, || {
            let registered = match crate::languages::LanguageRegistry::new(
                kit,
                |kit| ryo_language::factory::new(kit).files(),
                |kit| ryo_language::factory::new(kit).context(),
            )
            .connect()
            {
                Ok(set) => set,
                Err(error) => {
                    return render.fail(&error, crate::outcome::Outcome::Error);
                }
            };
            let start = cli.root.map_or(here, ryo_language::RootPath::from);
            let edge = crate::edge::Edge::new(start, machine, registered, render);
            match cli.resource {
                Resource::Query(subcommand) => query::QueryDispatcher::new(&edge).run(subcommand),
            }
        })
    }
}

/// The command tree, which the generated command-line contract test walks.
#[must_use = "inspect or run the constructed CLI command tree"]
pub fn command() -> clap::Command {
    // The format is the command line's, taken anywhere on it.
    ["format", "json", "quiet"]
        .into_iter()
        .fold(<Cli as clap::CommandFactory>::command(), |tree, id| {
            tree.mut_arg(id, |argument| argument.global(true))
        })
}

/// Where to report a problem, printed under the top-level help.
const SUPPORT: &str = concat!(
    "Report a problem: ",
    env!("CARGO_PKG_REPOSITORY"),
    "/issues"
);

/// `--no-color`, which every command takes: no styles, wherever the output goes.
#[must_use = "attach the --no-color argument to the CLI command"]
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
