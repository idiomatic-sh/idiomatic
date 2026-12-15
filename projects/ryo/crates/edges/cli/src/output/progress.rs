//! One line of progress on stderr while a long command works (clig.dev, Robustness): each
//! event a service emits with the target `progress`
//! (`tracing::info!(target: "progress", "checking {phase}")`), drawn with indicatif, only
//! when stderr is a terminal and `--quiet` was not asked.
//!
//! No process-global static holds the line: [`ProgressSlot`] is created once per run, handed to
//! the selected render, drawn into by the tracing layer, and settled when printing or exiting.
use indicatif::ProgressBar;
use std::io::IsTerminal as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::field::MakeVisitor as _;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::layer::{Context, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;

#[cfg(test)]
#[path = "progress_test.rs"]
mod tests;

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
    line: Arc<Mutex<Option<ProgressBar>>>,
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
                let bar = ProgressBar::new_spinner();
                bar.enable_steady_tick(Duration::from_millis(120_u64));
                bar
            })
            .set_message(message);
    }

    /// Mark the line active without drawing on the test process's terminal.
    #[cfg(test)]
    pub(super) fn mark_active(&self) {
        *self.line.lock().unwrap_or_else(PoisonError::into_inner) = Some(ProgressBar::hidden());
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
pub(crate) fn layer<S>(shown: ProgressShown) -> ProgressLine<impl Layer<S>>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    match shown {
        ProgressShown::Drawn(slot) if std::io::stderr().is_terminal() => {
            ProgressLine::Drawn(Layer::with_filter(
                Progress { slot },
                Targets::new().with_target("progress", Level::INFO),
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

impl<S: Subscriber> Layer<S> for Progress {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let message = message(event);
        self.slot.update(message);
    }
}

/// An event's `message` field.
fn message(event: &Event<'_>) -> String {
    let mut message = String::new();
    let fields = format::debug_fn(|out, field, value| {
        if field.name() == "message" {
            out.write_fmt(format_args!("{value:?}"))?;
        }
        Ok(())
    });
    event.record(&mut fields.make_visitor(Writer::new(&mut message)));
    message
}
