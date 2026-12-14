//! Record the structured tracing events visible to a caller during a session report.
use std::sync::{Arc, Mutex};
use tracing::{Event, Subscriber};
use tracing_subscriber::fmt::format::{FormatFields as _, Writer, debug_fn};
use tracing_subscriber::{Layer, layer::Context, prelude::*};

#[derive(Clone, Default)]
/// Events from one thread-local subscriber, in delivery order.
pub(crate) struct Events(Arc<Mutex<Vec<String>>>);

impl Events {
    /// Run the real adapter with this subscriber selected for the current thread.
    pub(crate) fn observe(&self, run: impl FnOnce()) {
        tracing::subscriber::with_default(tracing_subscriber::registry().with(self.clone()), run);
    }

    /// Take the recorded events after the call has completed.
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

impl<S: Subscriber> Layer<S> for Events {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        // Format each field independently of the subscriber's timestamps and presentation.
        let mut rendered = String::new();
        let formatter = debug_fn(|writer, field, value| {
            writer.write_fmt(format_args!("{}={value:?}\n", field.name()))
        });
        formatter
            .format_fields(Writer::new(&mut rendered), event)
            .expect("write fields into a string");
        let mut fields: Vec<_> = rendered.lines().collect();
        fields.sort_unstable();
        let metadata = event.metadata();
        let value = format!(
            "{}\t{}\t{}",
            metadata.level(),
            metadata.target(),
            fields.join("\t")
        );
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(value);
    }
}
