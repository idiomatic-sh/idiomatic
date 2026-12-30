//! Standalone event executor. Read a complete compiled pack once. Process
//! paths on stdin and publish a file only after its parser accepts EOF.
#![forbid(unsafe_code)]
#[path = "pack/blocks.rs"]
mod blocks;
#[cfg(test)]
#[path = "pack/contract_test.rs"]
mod contract_test;
#[path = "pack/evidence.rs"]
mod evidence;
#[path = "pack/json.rs"]
mod json;
#[path = "pack/names.rs"]
mod names;
#[path = "pack/normalize.rs"]
mod normalize;
#[path = "pack/ordered.rs"]
mod ordered;
#[path = "pack/plan.rs"]
mod plan;
#[path = "pack/publication.rs"]
mod publication;
#[path = "pack/routing.rs"]
mod routing;
#[path = "pack/service.rs"]
mod service;
#[path = "pack/shape.rs"]
mod shape;
#[path = "pack/values.rs"]
mod values;
use plan::Program;
use std::fs::File;
use std::io::{self, BufRead, BufWriter, Write};
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use stream_proof::batch::{Rows, distribute};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args
        .next()
        .ok_or_else(|| io::Error::other("expected a compiled plan"))?;
    let plan = Program::compile(io::BufReader::new(File::open(input)?), json::kind)?;
    json::validate(&plan)?;
    let mut accepted =
        BufWriter::new(File::create(args.next().ok_or_else(|| {
            io::Error::other("expected accepted paths destination")
        })?)?);
    let mut refused =
        BufWriter::new(File::create(args.next().ok_or_else(|| {
            io::Error::other("expected refused paths destination")
        })?)?);
    let accepted_paths = Mutex::new(&mut accepted);
    let refused_paths = Mutex::new(&mut refused);
    let runs = Mutex::new(ordered::Runs::new());
    distribute(
        thread::available_parallelism()?,
        io::stdin().lock().lines(),
        |paths| {
            let mut output = ordered::Batch::new(&runs);
            let mut good = Rows::new(&accepted_paths);
            let mut bad = Rows::new(&refused_paths);
            for name in paths {
                let name = name?;
                let path = Path::new(&name);
                let ledger = match json::run(&plan, path, File::open(path)?, &mut output) {
                    Ok(()) => {
                        output.flush()?;
                        &mut good
                    }
                    Err(error) if error.kind() == io::ErrorKind::InvalidData => &mut bad,
                    Err(error) => return Err(error),
                };
                writeln!(ledger, "{name}")?;
            }
            good.flush()?;
            bad.flush()
        },
    )?;
    accepted.flush()?;
    refused.flush()?;
    runs.into_inner()
        .map_err(|_| io::Error::other("output panicked"))?
        .publish(BufWriter::with_capacity(64 * 1024, io::stdout().lock()))
}
