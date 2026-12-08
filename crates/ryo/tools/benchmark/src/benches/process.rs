//! Launch and bound native worker processes and retain their raw output.
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// Store the complete output even when a worker fails or exceeds its resource limit.
pub(super) fn invoke(
    program: &Path,
    args: &[&str],
    directory: &Path,
    tag: &str,
    input: Stdio,
) -> io::Result<String> {
    let raw = directory.join(format!("{tag}.raw"));
    let errors = directory.join(format!("{tag}.stderr"));
    let status = Command::new("timeout")
        .args(["--kill-after=5s", "300s", "prlimit", "--as=536870912", "--"])
        .arg(program)
        .args(args)
        .stdin(input)
        .stdout(File::create_new(&raw)?)
        .stderr(File::create_new(&errors)?)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "{} {args:?} failed ({status}); see {}",
            program.display(),
            errors.display()
        )));
    }
    fs::read_to_string(raw)
}
