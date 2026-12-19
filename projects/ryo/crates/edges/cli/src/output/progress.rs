//! One line of progress on stderr while a long command works (clig.dev, Robustness): each
//! event a service emits with the target `progress`
//! (`tracing::info!(target: "progress", "checking {phase}")`), drawn with indicatif, only
//! when stderr is a terminal and `--quiet` was not asked.
//!
//! No process-global static holds the line: [`ProgressService`] is created once per run at the
//! composition root, handed behind [`ProgressSlotServicePort`] to the selected render, drawn into
//! by the scoped tracing layer, and settled when printing or exiting.
use indicatif::ProgressBar;
use std::io::IsTerminal as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tracing::subscriber::DefaultGuard;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::field::MakeVisitor as _;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::layer::{Context, SubscriberExt as _};

#[cfg(test)]
#[path = "progress_test.rs"]
mod tests;

/// Whether a render draws a progress line on stderr.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProgressMode {
    /// Draw progress events into the bound progress service when stderr is a terminal.
    Drawn,
    /// Suppress progress output (`--quiet`).
    Silent,
}

/// Port controlling one run's scoped stderr progress line without exposing concrete mutex state.
pub(crate) trait ProgressSlotServicePort: Clone + Send + Sync + 'static {
    /// Clears the progress line so an answer or error starts on a clean line.
    fn settle(&self);

    /// Installs a scoped default tracing subscriber drawing progress events when `mode` is
    /// [`ProgressMode::Drawn`] and stderr is a terminal.
    #[must_use = "keep the returned DefaultGuard alive for the duration of the command"]
    fn install(&self, mode: ProgressMode) -> Option<DefaultGuard>;
}

/// RAII guard settling a [`ProgressSlotServicePort`] on normal return and panic unwinding.
pub(crate) struct ProgressSettleGuard<P: ProgressSlotServicePort> {
    /// Progress service cleared when this guard drops.
    slot: P,
}

impl<P: ProgressSlotServicePort> ProgressSettleGuard<P> {
    /// Wraps `slot` so dropping the returned guard always settles its progress line.
    #[must_use = "bind ProgressSettleGuard to keep it alive until the invocation completes"]
    pub(crate) const fn new(slot: P) -> Self {
        Self { slot }
    }
}

impl<P: ProgressSlotServicePort> Drop for ProgressSettleGuard<P> {
    fn drop(&mut self) {
        self.slot.settle();
    }
}

/// The run's one progress line, shared between the tracing layer that draws into it and the
/// render that settles it before answers or errors.
#[derive(Clone, Debug, Default)]
pub(crate) struct ProgressService {
    /// Active indicatif spinner when a progress event has been drawn.
    line: Arc<Mutex<Option<ProgressBar>>>,
}

impl ProgressService {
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
    pub(crate) fn mark_active(&self) {
        *self.line.lock().unwrap_or_else(PoisonError::into_inner) = Some(ProgressBar::hidden());
    }

    /// Asserts that no progress bar is currently drawn (used in unit tests).
    #[cfg(test)]
    pub(crate) fn assert_no_bar(&self) {
        assert!(
            self.line
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none(),
            "settled slot holds no progress bar"
        );
    }
}

impl ProgressSlotServicePort for ProgressService {
    fn settle(&self) {
        let active = std::mem::take(&mut *self.line.lock().unwrap_or_else(PoisonError::into_inner));
        if let Some(bar) = active {
            bar.finish_and_clear();
        }
    }

    fn install(&self, mode: ProgressMode) -> Option<DefaultGuard> {
        (mode == ProgressMode::Drawn && std::io::stderr().is_terminal()).then(|| {
            let layer = Layer::with_filter(
                self.clone(),
                Targets::new().with_target("progress", Level::INFO),
            );
            let subscriber = tracing_subscriber::registry().with(layer);
            tracing::subscriber::set_default(subscriber)
        })
    }
}

impl<S: Subscriber> Layer<S> for ProgressService {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let text = message(event);
        self.update(text);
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
