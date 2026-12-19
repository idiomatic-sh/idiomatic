//! Live progress on stderr while a long command works (clig.dev, Robustness): each event a
//! service emits with the target `progress`
//! (`tracing::info!(target: "progress", "checking {phase}")`) is drawn with indicatif on a
//! terminal, or written as an immediately flushed plain line on non-TTY stderr (such as CI logs),
//! whenever `--quiet` was not asked.

#[cfg(test)]
#[path = "progress_test.rs"]
mod tests;

/// The one line of progress a long command draws on stderr, while one is drawn: taken
/// down by [`settle`] and drawn afresh by the next progress event.
static PROGRESS: std::sync::Mutex<Option<indicatif::ProgressBar>> = std::sync::Mutex::new(None);

/// Whether the command line asked for `--quiet`: progress and planned changes are
/// dropped then, as the answer is.
pub(super) static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The tracing layer that reports each `progress` event on stderr whenever `--quiet` was not
/// asked: as an indicatif spinner on a terminal, or as flushed plain lines when stderr is not a
/// terminal. The `timings` module adds it to the subscriber it installs.
#[must_use]
pub fn layer<S>() -> Option<impl tracing_subscriber::Layer<S>>
where
    S: tracing::Subscriber + for<'span> tracing_subscriber::registry::LookupSpan<'span>,
{
    let active = !QUIET.load(std::sync::atomic::Ordering::Relaxed);
    active.then(|| {
        tracing_subscriber::Layer::with_filter(
            Progress,
            tracing_subscriber::filter::Targets::new()
                .with_target("progress", tracing::Level::INFO),
        )
    })
}

/// Draws each `progress` event's message on stderr: an indicatif spinner on a terminal, or an
/// immediately flushed plain line when stderr is not a terminal.
struct Progress;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Progress {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        use std::io::IsTerminal as _;
        let mut message = Message::default();
        event.record(&mut message);
        let text = message.render();
        if text.is_empty() {
            return;
        }
        if std::io::stderr().is_terminal() {
            PROGRESS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_or_insert_with(|| {
                    let line = indicatif::ProgressBar::new_spinner();
                    line.enable_steady_tick(std::time::Duration::from_millis(120));
                    line
                })
                .set_message(text);
        } else {
            write_line(&mut std::io::stderr().lock(), &text);
        }
    }
}

/// Writes one non-TTY progress line and flushes immediately so CI logs stream in real time.
fn write_line(out: &mut impl std::io::Write, line: &str) {
    // Nothing is left to say when stderr is gone.
    drop(writeln!(out, "{line}"));
    drop(out.flush());
}

/// An event's `message` field, or structured tool-progress fields rendered for stderr.
#[derive(Default)]
struct Message {
    /// Explicit free-form `message` field, when recorded.
    text: String,
    /// Structured phase (`"start"` or `"done"`).
    phase: String,
    /// Structured tool id.
    tool: String,
    /// Elapsed wall seconds for a finished tool.
    secs: Option<f64>,
    /// Status text (`"ok"`, `"timed out"`, `"signalled"`, `"unstartable"`).
    status: String,
    /// Non-zero process exit code, when applicable.
    exit_code: Option<i64>,
}

impl Message {
    /// Renders either the explicit `message` or the structured per-tool progress line.
    fn render(self) -> String {
        if !self.text.is_empty() {
            return self.text;
        }
        match self.phase.as_str() {
            "start" => format!("[asymptote] start {}", self.tool),
            "done" => {
                let secs = self.secs.unwrap_or(0.0_f64);
                let outcome = match self.exit_code {
                    Some(code) => format!("exit {code}"),
                    None => self.status,
                };
                format!("[asymptote] done  {} ({secs:.1}s, {outcome})", self.tool)
            }
            _ => String::new(),
        }
    }
}

impl tracing::field::Visit for Message {
    fn record_f64(&mut self, field: &tracing::field::Field, value: f64) {
        if field.name() == "secs" {
            self.secs = Some(value);
        }
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        if field.name() == "exit_code" {
            self.exit_code = Some(value);
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        match field.name() {
            "phase" => value.clone_into(&mut self.phase),
            "tool" => value.clone_into(&mut self.tool),
            "status" => value.clone_into(&mut self.status),
            _ => {}
        }
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.text = format!("{value:?}");
        }
    }
}

/// Clears the progress line, so an answer, an error or a planned change starts on a
/// clean line; `resources::run` calls it once the command has ended.
pub fn settle() {
    let line = PROGRESS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(line) = line {
        line.finish_and_clear();
    }
}
