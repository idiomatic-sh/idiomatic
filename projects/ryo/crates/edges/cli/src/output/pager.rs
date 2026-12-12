//! A long answer on a terminal goes through the user's pager, `PAGER` or `less -FRX`, as
//! git, gh and jj page (clig.dev, Output). `PAGER` is the one environment variable a
//! command line reads, the `pager` exception `no-env-reads` names; this module, which
//! starts the pager, is the terminal's boundary.
//! Missing pager executables fall back to writing straight to the destination; other spawn or wait errors
//! propagate to the caller.

use crate::output::render::types::Destination;
use std::io::Write as _;

#[cfg(test)]
#[path = "pager_test.rs"]
mod tests;

/// A configured terminal pager program and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PagerCommand {
    /// Executable name or path.
    program: String,
    /// Arguments passed to the executable.
    args: Vec<String>,
}

impl PagerCommand {
    /// Default pager command (`less -FRX`): quit when the answer fits one screen, keep ANSI
    /// styles, and leave output on the screen.
    #[must_use = "inject the default PagerCommand into TerminalRender"]
    pub(crate) fn default_less() -> Self {
        Self {
            program: "less".to_owned(),
            args: vec!["-FRX".to_owned()],
        }
    }

    /// Resolves the pager from the `PAGER` environment variable, falling back to `less -FRX` when
    /// unset and returning `None` when empty or `cat`.
    #[must_use = "inject the resolved Option<PagerCommand> into TerminalRender"]
    pub(crate) fn from_env() -> Option<Self> {
        Self::from_var(std::env::var_os("PAGER"))
    }

    /// Parses `variable` (`PAGER`) into a pager command: unset yields `less -FRX`, empty or
    /// `cat` yields `None` (no paging), and any other value splits on whitespace.
    #[must_use = "use the parsed Option<PagerCommand> to decide whether to spawn a pager"]
    pub(crate) fn from_var(variable: Option<std::ffi::OsString>) -> Option<Self> {
        let Some(variable) = variable else {
            return Some(Self::default_less());
        };
        let text = variable.to_string_lossy();
        let mut words = text.split_whitespace();
        let program = words.next().filter(|word| *word != "cat")?;
        Some(Self {
            program: program.to_owned(),
            args: words.map(str::to_owned).collect(),
        })
    }

    /// Builds a [`std::process::Command`] from this pager specification.
    #[must_use = "spawn the configured pager command"]
    pub(crate) fn command(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        let _: &mut std::process::Command = command.args(&self.args);
        command
    }
}

/// Writes `answer`'s text through `pager` for a terminal console, styled as stdout would be,
/// and straight to the destination otherwise or when paging is disabled or the pager executable is not
/// installed. A pager the user quit early (`BrokenPipe`) took what they wanted.
///
/// # Errors
///
/// Returns an I/O error if writing to stdout fails or spawning/waiting on the pager fails for
/// reasons other than `NotFound` or `BrokenPipe`.
pub(crate) fn page_display(
    pager: Option<&PagerCommand>,
    destination: &Destination,
    answer: &dyn std::fmt::Display,
) -> std::io::Result<()> {
    use std::io::IsTerminal as _;
    let stdout = std::io::stdout();
    let child = match pager
        .filter(|_| matches!(destination, Destination::Console) && stdout.is_terminal())
    {
        Some(configured) => spawned(configured.command())?,
        None => None,
    };
    let Some(mut child) = child else {
        return destination.write(|locked| {
            write!(locked, "{answer}")?;
            locked.flush()
        });
    };
    let choice = anstream::AutoStream::choice(&stdout);
    let written = child.stdin.take().map_or(Ok(()), |mut pipe| {
        let sink: &mut dyn std::io::Write = &mut pipe;
        let mut styled = anstream::AutoStream::new(sink, choice);
        write!(styled, "{answer}").and_then(|()| styled.flush())
    });
    // The pager's own exit status is the user's business (they may quit any way they like); only waiting matters.
    let _: std::process::ExitStatus = child.wait()?;
    match written {
        Err(failed) if failed.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

/// Streams what `body` writes through `pager` for a terminal console, and straight to the destination
/// otherwise or when paging is disabled or the pager executable is not installed. Closes the pipe
/// after `body` returns and waits for the pager to exit.
///
/// # Errors
///
/// Returns an I/O error if spawning or waiting on the pager fails for reasons other than
/// `NotFound`.
pub(crate) fn page_with(
    pager: Option<&PagerCommand>,
    destination: &Destination,
    body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
) -> std::io::Result<()> {
    use std::io::IsTerminal as _;
    let stdout = std::io::stdout();
    let child = match pager
        .filter(|_| matches!(destination, Destination::Console) && stdout.is_terminal())
    {
        Some(configured) => spawned(configured.command())?,
        None => None,
    };
    let Some(mut child) = child else {
        destination.stream(body);
        return Ok(());
    };
    let choice = anstream::AutoStream::choice(&stdout);
    if let Some(input) = child.stdin.take() {
        let input: Box<dyn std::io::Write + Send> = Box::new(input);
        body(Box::new(std::io::BufWriter::new(
            anstream::AutoStream::new(input, choice),
        )));
    }
    let _: std::process::ExitStatus = child.wait()?;
    Ok(())
}

/// Starts `command` with piped stdin; returns `Ok(None)` when the executable is not installed so
/// the answer goes straight to the destination. Any other spawn failure propagates.
///
/// # Errors
///
/// Returns any spawn error other than [`std::io::ErrorKind::NotFound`].
pub(crate) fn spawned(
    mut command: std::process::Command,
) -> std::io::Result<Option<std::process::Child>> {
    match command.stdin(std::process::Stdio::piped()).spawn() {
        Ok(child) => Ok(Some(child)),
        Err(missing) if missing.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(failed) => Err(failed),
    }
}
