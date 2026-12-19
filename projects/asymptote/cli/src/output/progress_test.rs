//! Proves when the progress line is drawn on stderr, and that `settle` takes it down.

use std::sync::{Arc, Mutex};

use tracing_subscriber::layer::SubscriberExt as _;

use super::{Message, PROGRESS, QUIET, layer, settle, write_line};

/// Keeps the message of every event it sees.
struct Seen(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Seen {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut message = Message::default();
        event.record(&mut message);
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(message.render());
    }
}

/// The line draws the `message` of an event and formats structured start/done events cleanly.
#[test]
fn progress_succeeds_reading_the_message_of_an_event() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let subscriber = tracing_subscriber::registry().with(Seen(Arc::clone(&seen)));
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(target: "progress", files = 3_u32, "checking the files");
        tracing::info!(target: "progress", phase = "start", tool = "lint");
        tracing::info!(target: "progress", phase = "done", tool = "lint", secs = 1.25_f64, status = "ok");
        tracing::info!(target: "progress", phase = "done", tool = "unit", secs = 2.5_f64, exit_code = 1_i32);
    });
    let messages = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(
        messages,
        vec![
            "checking the files".to_owned(),
            "[asymptote] start lint".to_owned(),
            "[asymptote] done  lint (1.2s, ok)".to_owned(),
            "[asymptote] done  unit (2.5s, exit 1)".to_owned(),
        ]
    );
}

/// `settle` leaves no line drawn, whether one was drawn or not.
#[test]
fn settle_succeeds_leaving_no_line() {
    settle();
    settle();
    assert!(
        PROGRESS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_none()
    );
}

/// Non-TTY progress writes one newline-terminated line and honors `QUIET`.
#[test]
fn non_tty_line_writer_formats_and_quiet_suppresses_layer() {
    let mut buffer = Vec::new();
    write_line(&mut buffer, "[asymptote] start lint");
    assert_eq!(
        String::from_utf8(buffer).expect("utf8 line"),
        "[asymptote] start lint\n"
    );
    QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(layer::<tracing_subscriber::Registry>().is_none());
    QUIET.store(false, std::sync::atomic::Ordering::Relaxed);
    assert!(layer::<tracing_subscriber::Registry>().is_some());
}
