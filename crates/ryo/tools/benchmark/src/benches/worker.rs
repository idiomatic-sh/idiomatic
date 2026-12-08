//! Run intact stock Divan registrations on the calling thread at verified stack offsets.
use std::io::{self, Write as _};

/// Number of low address bytes covered by the stack-placement control.
const WINDOW: usize = 4096;
/// A live stack marker on a 16-byte boundary; the size also changes the frame stride.
#[repr(align(16))]
struct Pad<const BYTES: usize>([u8; BYTES]);

/// Keep each recursive frame alive until the stock registration returns.
#[inline(never)]
fn positioned<const BYTES: usize>(depth: u8, action: &mut dyn FnMut(usize)) {
    let pad = std::hint::black_box(Pad([0_u8; BYTES]));
    if depth == 0 {
        let address = std::ptr::from_ref(std::hint::black_box(&pad.0)).addr();
        std::hint::black_box(action)(address % WINDOW);
    } else {
        positioned::<BYTES>(depth - 1, action);
    }
    let _kept = std::hint::black_box(&pad);
}

/// Probe two depths, require all aligned residues to be reachable, then verify the actual frame.
#[inline(never)]
fn reach<const BYTES: usize>(
    target: usize,
    action: &mut impl FnMut(usize) -> io::Result<()>,
) -> io::Result<bool> {
    let mut initial = 0;
    positioned::<BYTES>(0, &mut |observed| initial = observed);
    let mut next = 0;
    positioned::<BYTES>(1, &mut |observed| next = observed);
    let stride = (next + WINDOW - initial) % WINDOW;
    // A stride of an odd number of 16-byte words visits all 256 positions.
    if stride % 32 != 16 {
        return Ok(false);
    }
    let Some(depth) =
        (0..=u8::MAX).find(|depth| (initial + usize::from(*depth) * stride) % WINDOW == target)
    else {
        return Ok(false);
    };
    let mut result = Ok(false);
    positioned::<BYTES>(depth, &mut |observed| {
        if observed == target {
            result = action(observed).map(|()| true);
        }
    });
    result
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
        let mut measure = |observed| {
            let mut divan = divan::Divan::default()
                .sample_count(samples)
                .sample_size(batch);
            for other in subjects {
                for other_size in [size, large] {
                    if (*other, other_size) != (name, requested) {
                        divan = divan.skip_exact(format!("{root}::{other}::{other_size}"));
                    }
                }
            }
            writeln!(
                io::stdout(),
                "GROWTH_NATIVE\t{name}\t{requested}\t{batch}\t{samples}\t{observed}"
            )?;
            let cost = super::sample(|| divan.run_benches());
            writeln!(
                io::stdout(),
                "GROWTH_FINISHED\t{}",
                cost.elapsed.wall.as_nanos()
            )?;
            io::stdout().flush()
        };
        if !reach::<17>(position, &mut measure)? && !reach::<33>(position, &mut measure)? {
            return Err(io::Error::other("unsupported native stack frame alignment"));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::UnexpectedEof,
        "stock schedule missing end marker",
    ))
}
