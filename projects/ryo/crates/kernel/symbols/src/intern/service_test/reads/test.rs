//! Reads on a dictionary service use its injected lookup operation.
use crate::lookup::interface::LookupServicePort;
use crate::lookup::types::{TextBytes, TextLookup};
use instrumentation::Off;

fn check(service: &impl LookupServicePort) {
    let origin = super::super::vocabulary();
    let print = TextBytes::from(&b"print"[..]);
    assert_eq!(service.count(&origin), 5.into());
    assert_eq!(service.text(&origin, 3.into()), print);
    assert_eq!(service.find(&origin, print), TextLookup::Found(3.into()));
}

#[test]
fn dictionary_reads() {
    let kit = Off;
    let history = crate::history::factory::new(kit);
    let lookup = crate::lookup::factory::new(kit, history.clone());
    check(&super::super::super::factory::new(kit, history, lookup));
}
