//! Behavioral proofs for [`KeptRunOffAdapter`].

use super::adapter::KeptRunOffAdapter;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::cache::types::KeptKey;
use crate::outbound::kept_run::factory::off as off_factory;
use crate::outbound::kept_run::fixtures::contract::check;
use crate::outbound::kept_run::interface::{KeptCall as _, KeptRunPort as _};
use crate::outbound::kept_run::types::KeptLookup;

#[test]
fn passes_contract_and_never_invokes_changed_producer() {
    let adapter = KeptRunOffAdapter::new(NoopInstruments);
    check(&adapter);

    let built = off_factory(NoopInstruments);
    check(&built);

    let call = built.lookup().expect("off lookup succeeds");
    let key = KeptKey([7_u8; 16]);
    assert_eq!(call.find(&key), KeptLookup::Miss);
    assert_eq!(call.find_file(&key, &key), KeptLookup::Miss);

    let mut invoked = 0_usize;
    built
        .keep(call, |_changes| {
            invoked += 1_usize;
        })
        .expect("off keep succeeds");
    assert_eq!(invoked, 0_usize, "off adapter must never invoke changed");
}
