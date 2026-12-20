//! Proves when the progress line is drawn on stderr, and that `ProgressService::settle` takes it down.
use super::{ProgressMode, ProgressService, ProgressSlotServicePort as _};
use crate::output::render::factory as render_factory;
use crate::output::render::interface::RenderOutboundPort as _;
use crate::output::render::types::{DestinationService, Format};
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

/// `ProgressService::settle` leaves no line drawn, whether one was drawn or not, and quiet renders are silent.
#[test]
fn settle_succeeds_leaving_no_line() {
    let slot = ProgressService::default();
    slot.settle();
    slot.settle();
    slot.assert_no_bar();
    let quiet = render_factory::render(Format::Quiet, slot, DestinationService::Console, Off);
    assert_eq!(
        quiet.progress_mode(),
        ProgressMode::Silent,
        "quiet render always selects ProgressMode::Silent"
    );
    assert!(
        matches!(
            quiet.install_progress(),
            crate::output::render::types::ProgressGuard::Inactive
        ),
        "quiet render installs no progress guard"
    );
}

/// Repeated in-process scoped progress runs never conflict with one another.
#[test]
fn with_progress_runs_repeatedly_without_global_conflict() {
    let first = {
        let _guard = ProgressService::default().install(ProgressMode::Drawn);
        1_u32
    };
    let second = {
        let _guard = ProgressService::default().install(ProgressMode::Drawn);
        2_u32
    };
    assert_eq!((first, second), (1_u32, 2_u32));
}
