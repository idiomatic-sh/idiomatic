//! Run the selected production dictionary workload.
#![expect(
    clippy::inline_modules,
    reason = "native modules connect the package's prescribed Cargo suite and support paths"
)]
/// Register each service subject under its native benchmark module.
mod suites {
    pub(crate) mod intern;
    pub(crate) mod lookup;
}
use suites::{intern, lookup};

use ryo_replay::Suite;
use std::{
    io::{self, Write as _},
    process::{Command, Stdio},
};

/// Smaller size for the independent two-size growth checks.
const SIZE: u32 = 256;

/// Growth report keys for this package.
const SUBJECTS: &[&str] = &[
    "intern",
    "reserve",
    "intern_all",
    "count",
    "find",
    "text",
    "layer",
    "same",
    "base",
    "clear",
    "freeze",
    "seeded",
    "share",
    "retained_shares",
    "shared_seed_workers",
    "single_child_layers",
];

/// Register growth cases at the top level so each result has the same stable report key.
macro_rules! growth_cases {
    ($module:ident => $($case:ident),+ $(,)?) => {
        $(
            #[divan::bench(args = [SIZE, 4 * SIZE])]
            fn $case(bencher: divan::Bencher<'_, '_>, size: u32) {
                $module::$case(bencher, size);
            }
        )+
    };
}

growth_cases!(intern => intern, reserve, intern_all, base, layer, clear, freeze, share, retained_shares, shared_seed_workers, single_child_layers, seeded);
growth_cases!(lookup => count, find, text, same);

/// Use the dev runner's common parser to price the existing N/4N growth checks.
fn growth(samples: u32) -> io::Result<()> {
    let child = Command::new(std::env::current_exe()?)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(io::Error::other(child.status.to_string()));
    }
    io::stdout().lock().write_all(&child.stdout)?;
    let table = str::from_utf8(&child.stdout).map_err(io::Error::other)?;
    ryo_replay::report::write(SUBJECTS, table, SIZE, &mut io::stdout().lock())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    if let [flag, count] = args.as_slice() {
        if flag == "--divan-samples" {
            divan::Divan::default()
                .sample_count(count.parse()?)
                .run_benches();
            return Ok(());
        }
        if flag == "--sample-count" {
            return Ok(growth(count.parse()?)?);
        }
    }
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<intern::InternReplay>(intern::builder::MANIFEST)?;
    suite.run::<lookup::LookupReplay>(intern::builder::MANIFEST)?;
    Ok(suite.finish()?)
}
