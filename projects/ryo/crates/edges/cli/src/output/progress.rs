//! One line of progress on stderr while a long command works (clig.dev, Robustness): each
//! event a service emits with the target `progress`
//! (`tracing::info!(target: "progress", "checking {phase}")`), drawn with indicatif, only
//! when stderr is a terminal and `--quiet` was not asked.
//!
//! No process-global static holds the line: [`ProgressSlot`] is created once per run, handed to
//! the selected render, drawn into by the tracing layer, and settled when printing or exiting.

#[cfg(test)]
#[path = "progress_test.rs"]
mod tests;

use std::sync::{Arc, Mutex, PoisonError};

/// Whether a render draws a progress line on stderr.
#[derive(Clone, Debug)]
pub(crate) enum ProgressShown {
    /// Draw progress events into this slot when stderr is a terminal.
    Drawn(ProgressSlot),
    /// Suppress progress output (`--quiet`).
    Silent,
}

/// The run's one progress line, shared between the tracing layer that draws into it and the
/// render that settles it before answers or errors.
#[derive(Clone, Debug, Default)]
pub(crate) struct ProgressSlot {
    /// Active indicatif spinner when a progress event has been drawn.
    line: Arc<Mutex<Option<indicatif::ProgressBar>>>,
}

impl ProgressSlot {
    /// Clears the progress line so an answer or error starts on a clean line.
    pub(crate) fn settle(&self) {
        let active = std::mem::take(&mut *self.line.lock().unwrap_or_else(PoisonError::into_inner));
        if let Some(bar) = active {
            bar.finish_and_clear();
        }
    }

    /// Updates or starts the progress spinner with `message`.
    fn update(&self, message: String) {
        self.line
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| {
                let bar = indicatif::ProgressBar::new_spinner();
                bar.enable_steady_tick(std::time::Duration::from_millis(120_u64));
                bar
            })
            .set_message(message);
    }

    /// Mark the line active without drawing on the test process's terminal.
    #[cfg(test)]
    pub(super) fn mark_active(&self) {
        *self.line.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(indicatif::ProgressBar::hidden());
    }

    /// Asserts that no progress bar is currently drawn (used in unit tests).
    #[cfg(test)]
    pub(super) fn assert_no_bar(&self) {
        assert!(
            self.line
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none(),
            "settled slot holds no progress bar"
        );
    }
}

/// The progress line's two cases, named in place of an `Option`.
#[derive(Debug)]
pub(crate) enum ProgressLine<L> {
    /// Stderr is a terminal and `--quiet` was not asked: the layer that draws the line.
    Drawn(L),
    /// Stderr is a file or a pipe, or `--quiet` was asked: nothing is installed.
    Silent,
}

/// The tracing layer that draws each `progress` event into `shown`'s [`ProgressSlot`]:
/// present only when stderr is a terminal and `shown` is [`ProgressShown::Drawn`].
#[must_use = "install the returned ProgressLine into the tracing subscriber"]
pub(crate) fn layer<S>(shown: ProgressShown) -> ProgressLine<impl tracing_subscriber::Layer<S>>
where
    S: tracing::Subscriber + for<'span> tracing_subscriber::registry::LookupSpan<'span>,
{
    use std::io::IsTerminal as _;
    match shown {
        ProgressShown::Drawn(slot) if std::io::stderr().is_terminal() => {
            ProgressLine::Drawn(tracing_subscriber::Layer::with_filter(
                Progress { slot },
                tracing_subscriber::filter::Targets::new()
                    .with_target("progress", tracing::Level::INFO),
            ))
        }
        ProgressShown::Drawn(_) | ProgressShown::Silent => ProgressLine::Silent,
    }
}

/// Runs `body` with the progress layer installed as the scoped default subscriber when stderr is
/// a terminal and `shown` draws progress; runs `body` directly otherwise.
///
/// Using a scoped default instead of a process-global subscriber keeps repeated in-process CLI
/// runs free of global-subscriber conflicts on a terminal.
pub(crate) fn with_progress<R>(shown: ProgressShown, body: impl FnOnce() -> R) -> R {
    use tracing_subscriber::layer::SubscriberExt as _;
    match layer(shown) {
        ProgressLine::Drawn(progress) => {
            let subscriber = tracing_subscriber::registry().with(progress);
            tracing::subscriber::with_default(subscriber, body)
        }
        ProgressLine::Silent => body(),
    }
}

/// Draws each `progress` event's message into `slot`.
struct Progress {
    /// Shared progress line handle owned by the run.
    slot: ProgressSlot,
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Progress {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let message = message(event);
        self.slot.update(message);
    }
}

/// An event's `message` field.
fn message(event: &tracing::Event<'_>) -> String {
    use tracing_subscriber::field::MakeVisitor as _;
    use tracing_subscriber::fmt::format::{Writer, debug_fn};
    let mut message = String::new();
    let fields = debug_fn(|out, field, value| {
        if field.name() == "message" {
            out.write_fmt(format_args!("{value:?}"))?;
        }
        Ok(())
    });
    event.record(&mut fields.make_visitor(Writer::new(&mut message)));
    message
}
