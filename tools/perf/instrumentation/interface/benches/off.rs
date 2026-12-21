//! Compare useful work with Off and calibrate the instruction and allocation checks.
use instrumentation::{
    CountName, Instruments, MeasurementCount, Off, OutcomeName, PointName, count_literal,
    outcome_literal, point_literal,
};
use std::hint::black_box;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

const SIZE: u64 = 4096;
const POINT: PointName = point_literal(b"probe.step");
const DONE: OutcomeName = outcome_literal(b"done");
const ELEMENTS: CountName = count_literal(b"elements");
static TOTAL: AtomicU64 = AtomicU64::new(0);
type Step = fn(u64) -> u64;

#[derive(Clone, Copy)]
struct Counted;

impl Instruments for Counted {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, (): (), counts: &[MeasurementCount]) {
        for count in counts {
            TOTAL.fetch_add(count.value.into(), Ordering::Relaxed);
        }
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

#[inline(never)]
fn bare_step(value: u64) -> u64 {
    value.wrapping_add(1)
}

struct Probe<I> {
    instruments: I,
}

impl<I: Instruments> Probe<I> {
    const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    fn step(&self, value: u64) -> u64 {
        let start = self.instruments.enter(POINT);
        let answer = value.wrapping_add(1);
        self.instruments.outcome(POINT, DONE);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: ELEMENTS,
                value: 1.into(),
            }],
        );
        answer
    }
}

const OFF_PROBE: Probe<Off> = Probe::new(Off);
const COUNTED_PROBE: Probe<Counted> = Probe::new(Counted);

#[inline(never)]
fn off_step(value: u64) -> u64 {
    OFF_PROBE
        .instruments
        .measure_result(POINT, || {
            Off.measure_leaf_with_counts(
                POINT,
                &[MeasurementCount {
                    name: ELEMENTS,
                    value: value.into(),
                }],
                || Ok::<_, std::convert::Infallible>(OFF_PROBE.step(value)),
            )
        })
        .unwrap_or_else(|never| match never {})
}

#[inline(never)]
fn span_step(value: u64) -> u64 {
    let guard = OFF_PROBE.instruments.span(POINT);
    let mut items = (1..=2).map(move |offset| {
        let _guard = &guard;
        value.wrapping_add(offset)
    });
    items.next().unwrap()
}

#[inline(never)]
fn counted_step(value: u64) -> u64 {
    COUNTED_PROBE.step(value)
}

#[inline(never)]
fn allocating_step(value: u64) -> u64 {
    *black_box(Box::new(value.wrapping_add(1)))
}

// Callgrind enters this identical boundary once for every mode.
#[inline(never)]
fn probe_region(step: Step, size: u64) -> u64 {
    (0..size)
        .map(|input| black_box(step(black_box(input))))
        .sum()
}

#[divan::bench(args = [SIZE, 4 * SIZE])]
fn bare_probe(size: u64) -> u64 {
    probe_region(black_box(bare_step), size)
}

#[divan::bench(args = [SIZE, 4 * SIZE])]
fn off_probe(size: u64) -> u64 {
    probe_region(black_box(off_step), size)
}

#[divan::bench(args = [SIZE, 4 * SIZE])]
fn span_probe(size: u64) -> u64 {
    probe_region(black_box(span_step), size)
}

fn step(name: &str) -> io::Result<Step> {
    match name {
        "bare" => Ok(bare_step),
        "off" => Ok(off_step),
        "span" => Ok(span_step),
        "counted" => Ok(counted_step),
        "allocating" => Ok(allocating_step),
        _ => Err(io::Error::other("unknown instruction/allocation control")),
    }
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|s| s != "--bench")
        .collect();
    match args.as_slice() {
        [flag, mode] if flag == "--ir" => {
            let answer = probe_region(black_box(step(mode)?), SIZE);
            println!("answer={answer} observed={}", TOTAL.load(Ordering::Relaxed));
        }
        [flag, mode] if flag == "--allocations" => {
            let selected = step(mode)?;
            let _profiler = dhat::Profiler::builder().testing().build();
            let before = dhat::HeapStats::get().total_blocks;
            let answer = probe_region(black_box(selected), SIZE);
            let blocks = dhat::HeapStats::get().total_blocks - before;
            println!("answer={answer} allocations={blocks}");
        }
        [flag, mode] if flag == "--same-code" => {
            println!("{}", std::ptr::fn_addr_eq(bare_step as Step, step(mode)?));
        }
        _ => divan::main(),
    }
    Ok(())
}
