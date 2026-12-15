//! Run intact stock Divan registrations on the calling thread at verified stack offsets.
use std::io::{self, Write as _};

/// Number of low address bytes covered by the stack-placement control.
const WINDOW: usize = 4096;
/// A live stack marker on a 16-byte boundary; the size also changes the frame stride.
#[repr(align(16))]
struct Pad<const BYTES: usize>([u8; BYTES]);

/// Keep each recursive frame alive until the stock registration returns.
#[inline(never)]
fn positioned<const BYTES: usize>(depth: u8, action: &mut dyn FnMut()) {
    let pad = std::hint::black_box(Pad([0_u8; BYTES]));
    if depth == 0 {
        std::hint::black_box(action)();
    } else {
        positioned::<BYTES>(depth - 1, action);
    }
    let _kept = std::hint::black_box(&pad);
}

/// Observe the live marker in the frame immediately calling native Divan, in both probe and run modes.
#[inline(never)]
fn invoke(divan: &divan::Divan, target: Option<usize>) -> io::Result<usize> {
    let marker = Pad([0_u8; 16]);
    let address = std::ptr::from_ref(std::hint::black_box(&marker.0)).addr() % WINDOW;
    if let Some(expected) = target {
        if address != expected {
            return Err(io::Error::other(
                "native caller did not reach the calibrated stack position",
            ));
        }
        divan.run_benches();
    }
    let _kept = std::hint::black_box(&marker);
    Ok(address)
}

/// Probe and run through the identical stack and clock call paths.
#[inline(never)]
fn run_at<const BYTES: usize>(
    depth: u8,
    target: Option<usize>,
    divan: &divan::Divan,
) -> io::Result<(usize, u128)> {
    let mut result = Err(io::Error::other("native stack callback missing"));
    positioned::<BYTES>(depth, &mut || {
        let sample = super::sample(|| invoke(divan, target));
        result = sample
            .output
            .map(|address| (address, sample.elapsed.wall.as_nanos()));
    });
    result
}

/// Require all aligned residues to be reachable and attest the actual invocation and stack stride.
fn reach<const BYTES: usize>(target: usize, divan: &divan::Divan) -> io::Result<bool> {
    let initial = run_at::<BYTES>(0, None, divan)?.0;
    let next = run_at::<BYTES>(1, None, divan)?.0;
    let stride = (next + WINDOW - initial) % WINDOW;
    if stride % 32 != 16 {
        return Ok(false);
    }
    let Some(depth) =
        (0..=u8::MAX).find(|depth| (initial + usize::from(*depth) * stride) % WINDOW == target)
    else {
        return Ok(false);
    };
    let (observed, wall) = run_at::<BYTES>(depth, Some(target), divan)?;
    writeln!(io::stdout(), "GROWTH_FINISHED\t{wall}\t{observed}\t{BYTES}")?;
    io::stdout().flush()?;
    Ok(true)
}

/// Select the stock `root::subject::size` registrations. Nested groups such as
/// `root::provider::operation::variant` are timed independently by the caller.
/// Unexpected top-level subjects still reach the strict growth report.
#[must_use = "Run the paired registrations with the requested sample count."]
pub fn paired_benches() -> divan::Divan {
    // A named leaf (including an argument-free provider operation) or a
    // deeper path cannot be a top-level numeric input size.
    divan::Divan::default().skip_regex("::[^:]+::[0-9]*[^0-9]")
}

/// Select the remaining registrations without renaming them or timing a pair twice.
#[must_use = "Run the provider registrations separately from the paired report."]
pub fn variant_benches() -> divan::Divan {
    divan::Divan::default().skip_regex("^[^:]+::[^:]+::[0-9]+$")
}

/// Run the native subject/size/iterations/samples/position requests until the explicit end marker.
/// The caller's stock registrations own input preparation, timing and result destruction.
///
/// # Errors
///
/// Rejects incomplete schedules, invalid registration dimensions and unsupported frame layouts.
/// Propagates failures while reading the request or writing its receipt.
pub fn run(subjects: &[&str], size: u32, root: &str, input: impl io::BufRead) -> io::Result<()> {
    let large = size
        .checked_mul(4)
        .filter(|&value| value > 0)
        .ok_or_else(|| io::Error::other("invalid native input sizes"))?;
    writeln!(
        io::stderr(),
        "GROWTH_READY\t{size}\t{}",
        subjects.join("\t")
    )?;
    for line in input.lines() {
        let line = line?;
        if line == "end" {
            return Ok(());
        }
        let mut fields = line.split('\t');
        let name = fields
            .next()
            .filter(|name| subjects.contains(name))
            .ok_or_else(|| io::Error::other("unknown stock registration"))?;
        let mut number = || {
            fields
                .next()
                .ok_or_else(|| io::Error::other("missing stock argument"))?
                .parse::<u32>()
                .map_err(io::Error::other)
        };
        let requested = number()?;
        let batch = number()?;
        let samples = number()?;
        let position = usize::try_from(number()?).map_err(io::Error::other)?;
        if ![size, large].contains(&requested)
            || batch == 0
            || samples == 0
            || batch.checked_mul(samples).is_none()
            || position >= WINDOW
            || !position.is_multiple_of(16)
            || fields.next().is_some()
        {
            return Err(io::Error::other(
                "invalid stock workload dimensions or position",
            ));
        }
        let mut divan = paired_benches().sample_count(samples).sample_size(batch);
        for other in subjects {
            for other_size in [size, large] {
                if (*other, other_size) != (name, requested) {
                    divan = divan.skip_exact(format!("{root}::{other}::{other_size}"));
                }
            }
        }
        writeln!(
            io::stdout(),
            "GROWTH_NATIVE\t{name}\t{requested}\t{batch}\t{samples}\t{position}"
        )?;
        if !reach::<17>(position, &divan)? && !reach::<33>(position, &divan)? {
            return Err(io::Error::other("unsupported native stack frame alignment"));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::UnexpectedEof,
        "stock schedule missing end marker",
    ))
}
