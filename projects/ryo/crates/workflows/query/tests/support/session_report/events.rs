//! Record the structured tracing events visible to a caller during a session report.
use std::fmt::Debug;
use std::sync::{Arc, Mutex};
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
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

#[derive(Default)]
/// Stable field rendering independent of the subscriber formatter and timestamp.
struct Fields(Vec<String>);

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.push(format!("{}={value:?}", field.name()));
    }
}

impl<S: Subscriber> Layer<S> for Events {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        fields.0.sort_unstable();
        let metadata = event.metadata();
        let value = format!(
            "{}\t{}\t{}",
            metadata.level(),
            metadata.target(),
            fields.0.join("\t")
        );
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(value);
    }
}
