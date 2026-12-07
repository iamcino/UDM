//! Opt-in diagnostic subscriber; observes existing transport events only.
use std::sync::atomic::{AtomicU64, Ordering};
use tracing::{span, Event, Metadata, Subscriber};
struct Timing(AtomicU64);
impl Subscriber for Timing {
    fn enabled(&self, m: &Metadata<'_>) -> bool {
        m.target().starts_with("usagi::net")
    }
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(self.0.fetch_add(1, Ordering::Relaxed))
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn event(&self, event: &Event<'_>) {
        struct Fields(String);
        impl tracing::field::Visit for Fields {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!(" {}={value:?}", field.name()));
            }
        }
        let mut fields = Fields(String::new());
        event.record(&mut fields);
        println!(
            "S2 NET time={:?} target={}{}",
            std::time::SystemTime::now(),
            event.metadata().target(),
            fields.0
        );
    }
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}
pub fn install() {
    if std::env::var_os("S2_TIMING").is_some() {
        let _ = tracing::subscriber::set_global_default(Timing(AtomicU64::new(1)));
    }
}
