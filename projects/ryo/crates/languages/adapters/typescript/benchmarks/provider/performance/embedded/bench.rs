//! Embedded script extraction through both production adapters.
use crate::Workload;
use divan::Bencher;
/// Measure each declared adapter using a representative input.
#[divan::bench(args=["vue","svelte"])]
fn scripts(bencher: Bencher<'_, '_>, extension: &str) {
    let inputs = vec![(
        format!("widget.{extension}"),
        String::from("<script lang=\"ts\">const answer:number=42;</script>"),
    )];
    crate::link_provider(Workload::Replay(bencher, inputs));
}
