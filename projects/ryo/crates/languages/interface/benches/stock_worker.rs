//! Stock-worker protocol and Divan report helpers for `performance`.

use super::{OPERATIONS, SIZE};
use divan::Divan;
use std::io::{BufRead, Error as IoError, ErrorKind, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{hint, io};

/// Number of low address bytes covered by the stock-worker stack-placement control.
const STACK_WINDOW: usize = 4096_usize;

/// A live stack marker on a 16-byte boundary whose size shifts the recursive frame stride.
#[repr(align(16))]
struct StackPad<const BYTES: usize>([u8; BYTES]);

/// Captures the standard Divan report without wrapping a second clock around measured work.
pub(super) fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(IoError::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(IoError::other)
}

/// Print both the Divan table and its per-element scaling costs.
pub(super) fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Keep each recursive frame alive until the stock registration returns.
#[inline(never)]
fn positioned<const BYTES: usize>(depth: u8, action: &mut dyn FnMut()) {
    let pad = hint::black_box(StackPad([0_u8; BYTES]));
    if depth == 0_u8 {
        hint::black_box(action)();
    } else {
        positioned::<BYTES>(depth - 1_u8, action);
    }
    let _kept = hint::black_box(&pad);
}

/// Observe the live marker in the frame calling native Divan, in both probe and run modes.
#[inline(never)]
fn invoke_divan(divan: &Divan, target: Option<usize>) -> IoResult<usize> {
    let marker = StackPad([0_u8; 16]);
    let address = std::ptr::from_ref(hint::black_box(&marker.0)).addr() % STACK_WINDOW;
    if let Some(expected) = target {
        if address != expected {
            return Err(IoError::other(
                "native caller did not reach the calibrated stack position",
            ));
        }
        divan.run_benches();
    }
    let _kept = hint::black_box(&marker);
    Ok(address)
}

/// Probe and run through identical stack and clock call paths.
#[inline(never)]
fn run_at<const BYTES: usize>(
    depth: u8,
    target: Option<usize>,
    divan: &Divan,
) -> IoResult<(usize, u128)> {
    let mut result = Err(IoError::other("native stack callback missing"));
    positioned::<BYTES>(depth, &mut || {
        let timed = ryo_replay::sample(|| invoke_divan(divan, target));
        result = timed
            .output
            .map(|address| (address, timed.elapsed.wall.as_nanos()));
    });
    result
}

/// Reach the target aligned stack residue and attest the invocation.
fn reach_position<const BYTES: usize>(target: usize, divan: &Divan) -> IoResult<bool> {
    let initial = run_at::<BYTES>(0_u8, None, divan)?.0;
    let next = run_at::<BYTES>(1_u8, None, divan)?.0;
    let stride = (next + STACK_WINDOW - initial) % STACK_WINDOW;
    if stride % 32_usize != 16_usize {
        return Ok(false);
    }
    let Some(depth) = (0_u8..=u8::MAX)
        .find(|depth| (initial + usize::from(*depth) * stride) % STACK_WINDOW == target)
    else {
        return Ok(false);
    };
    let (observed, wall) = run_at::<BYTES>(depth, Some(target), divan)?;
    writeln!(io::stdout(), "GROWTH_FINISHED\t{wall}\t{observed}\t{BYTES}")?;
    io::stdout().flush()?;
    Ok(true)
}

/// Execute the stock-worker schedule protocol over `input`.
pub(super) fn run_stock_worker(input: impl BufRead) -> IoResult<()> {
    let large = SIZE
        .checked_mul(4_u32)
        .ok_or_else(|| IoError::other("invalid native input sizes"))?;
    let root = env!("CARGO_CRATE_NAME");
    writeln!(
        io::stderr(),
        "GROWTH_READY\t{SIZE}\t{}",
        OPERATIONS.join("\t")
    )?;
    for line in input.lines() {
        let line = line?;
        if line == "end" {
            return Ok(());
        }
        let mut fields = line.split('\t');
        let name = fields
            .next()
            .filter(|candidate| OPERATIONS.contains(candidate))
            .ok_or_else(|| IoError::other("unknown stock registration"))?;
        let mut next_u32 = || {
            fields
                .next()
                .ok_or_else(|| IoError::other("missing stock argument"))?
                .parse::<u32>()
                .map_err(IoError::other)
        };
        let requested = next_u32()?;
        let batch = next_u32()?;
        let samples = next_u32()?;
        let position = usize::try_from(next_u32()?).map_err(IoError::other)?;
        if ![SIZE, large].contains(&requested)
            || batch == 0_u32
            || samples == 0_u32
            || batch.checked_mul(samples).is_none()
            || position >= STACK_WINDOW
            || !position.is_multiple_of(16_usize)
            || fields.next().is_some()
        {
            return Err(IoError::other(
                "invalid stock workload dimensions or position",
            ));
        }
        let mut divan = Divan::default().sample_count(samples).sample_size(batch);
        for other in OPERATIONS {
            for other_size in [SIZE, large] {
                if (other, other_size) != (name, requested) {
                    divan = divan.skip_exact(format!("{root}::{other}::{other_size}"));
                }
            }
        }
        writeln!(
            io::stdout(),
            "GROWTH_NATIVE\t{name}\t{requested}\t{batch}\t{samples}\t{position}"
        )?;
        if !reach_position::<17_usize>(position, &divan)?
            && !reach_position::<33_usize>(position, &divan)?
        {
            return Err(IoError::other("unsupported native stack frame alignment"));
        }
    }
    Err(IoError::new(
        ErrorKind::UnexpectedEof,
        "stock schedule missing end marker",
    ))
}
