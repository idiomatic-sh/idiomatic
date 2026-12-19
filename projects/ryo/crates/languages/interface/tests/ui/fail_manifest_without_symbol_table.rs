//! A recorder cannot stand in for a manifest symbol table.
use instrumentation::Off;
use ryo_language::connection::concepts::manifest;

fn main() {
    let _worker = manifest::factory::new(Off, Off);
}
