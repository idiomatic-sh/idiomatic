//! Run the selected production dictionary workload.
mod suites {
    pub(crate) mod intern;
    pub(crate) mod lookup;
}
use suites::{intern, lookup};

// The benchmark and contract targets share the decoder for the crate-owned capture.
mod builder {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/intern/builder.rs"
    ));
}

use ryo_replay::{Capture, Suite};
use std::{
    io::{self, Write as _},
    process::{Command, Stdio},
};

/// Smaller size for the independent two-size growth checks.
const SIZE: u32 = 256;

/// Spellings in their observed order from the same Django capture.
#[expect(
    clippy::expect_used,
    reason = "Divan's registered growth functions cannot propagate an invalid capture; fail the target"
)]
fn growth_words(count: u32) -> Vec<Box<[u8]>> {
    let capture = Capture::load(std::path::Path::new(CAPTURE)).expect("pinned growth input");
    builder::restore(&capture)
        .expect("valid growth fixture")
        .calls
        .into_iter()
        .take(usize::try_from(count).unwrap_or(usize::MAX))
        .map(|call| call.spelling)
        .collect()
}

/// Fill the measured prefix before Divan begins timing a read operation.
fn populated(words: &[Box<[u8]>]) -> ryo_symbols::Dictionary {
    use ryo_symbols::{FrozenDictionary, Intern as _, intern::service::layer};
    let mut dict = layer(&FrozenDictionary::default());
    for text in words {
        let _id = dict.intern(text.as_ref().into());
    }
    dict
}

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

growth_cases!(intern => intern, reserve, intern_all, base, layer, clear, freeze, share, seeded);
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

/// The crate-owned sequence recorded from the production engine.
const CAPTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/intern/django-words/case.toml"
);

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
    let mut suite = Suite::from_env()?;
    suite.run::<intern::InternReplay>(CAPTURE)?;
    suite.run::<lookup::LookupReplay>(CAPTURE)?;
    Ok(suite.finish()?)
}
