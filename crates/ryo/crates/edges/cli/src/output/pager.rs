//! A long answer on a terminal goes through the injected pager command (`less -FRX` by default).
//! Missing pager executables fall back to writing straight to stdout; other spawn or wait errors
//! propagate to the caller.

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

    /// Builds a [`std::process::Command`] from this pager specification.
    #[must_use = "spawn the configured pager command"]
    pub(crate) fn command(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        let _: &mut std::process::Command = command.args(&self.args);
        command
    }
}

/// Writes `answer`'s text through `pager` when stdout is a terminal, styled as stdout would be,
/// and straight to stdout otherwise or when the pager executable is not installed. A pager the
/// user quit early (`BrokenPipe`) took what they wanted.
///
/// # Errors
///
/// Returns an I/O error if writing to stdout fails or spawning/waiting on the pager fails for
/// reasons other than `NotFound` or `BrokenPipe`.
pub(crate) fn page_display(
    pager: &PagerCommand,
    answer: &dyn std::fmt::Display,
) -> std::io::Result<()> {
    use std::io::IsTerminal as _;
    let stdout = std::io::stdout();
    let child = if stdout.is_terminal() {
        spawned(pager.command())?
    } else {
        None
    };
    let Some(mut child) = child else {
        let mut locked = anstream::stdout().lock();
        write!(locked, "{answer}")?;
        return locked.flush();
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

/// Streams what `body` writes through `pager` when stdout is a terminal, and straight to stdout
/// otherwise or when the pager executable is not installed. Closes the pipe after `body` returns
/// and waits for the pager to exit.
///
/// # Errors
///
/// Returns an I/O error if spawning or waiting on the pager fails for reasons other than
/// `NotFound`.
pub(crate) fn page_with(
    pager: &PagerCommand,
    body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
) -> std::io::Result<()> {
    use std::io::IsTerminal as _;
    let stdout = std::io::stdout();
    let child = if stdout.is_terminal() {
        spawned(pager.command())?
    } else {
        None
    };
    let Some(mut child) = child else {
        body(Box::new(std::io::BufWriter::new(anstream::stdout())));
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
/// the answer goes straight to stdout. Any other spawn failure propagates.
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
