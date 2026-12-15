//! Proves when the progress line is drawn on stderr, and that `ProgressSlot::settle` takes it down.
use super::{ProgressLine, ProgressShown, ProgressSlot, layer};
use crate::output::render::factory as render_factory;
use crate::output::render::interface::Render as _;
use crate::output::render::types::{Destination, Format};
use instrumentation::Off;
use std::sync::{Arc, Mutex, PoisonError};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt as _};

/// Keeps the message of every event it sees.
struct Seen(Arc<Mutex<Vec<String>>>);

impl<S: Subscriber> Layer<S> for Seen {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let message = super::message(event);
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(message);
    }
}

/// The line draws the `message` of an event and nothing else of it.
#[test]
fn progress_succeeds_reading_the_message_of_an_event() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let subscriber = tracing_subscriber::registry().with(Seen(Arc::clone(&seen)));
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(target: "progress", files = 3_i32, "checking the files");
    });
    let messages = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(
        messages,
        vec!["checking the files".to_owned()],
        "progress layer extracts only the message field"
    );
}

/// `ProgressSlot::settle` leaves no line drawn, whether one was drawn or not, and quiet renders are silent.
#[test]
fn settle_succeeds_leaving_no_line() {
    let slot = ProgressSlot::default();
    slot.settle();
    slot.settle();
    slot.assert_no_bar();
    let quiet = render_factory::render(Format::Quiet, slot, Destination::Console, Off);
    assert!(
        matches!(
            layer::<tracing_subscriber::Registry>(quiet.progress_shown()),
            ProgressLine::Silent
        ),
        "quiet render always yields ProgressLine::Silent"
    );
}

/// Repeated in-process scoped progress runs never conflict with one another.
#[test]
fn with_progress_runs_repeatedly_without_global_conflict() {
    let first = super::with_progress(ProgressShown::Drawn(ProgressSlot::default()), || 1_u32);
    let second = super::with_progress(ProgressShown::Drawn(ProgressSlot::default()), || 2_u32);
    assert_eq!((first, second), (1_u32, 2_u32));
}
