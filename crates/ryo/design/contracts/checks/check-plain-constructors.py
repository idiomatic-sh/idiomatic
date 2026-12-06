#!/usr/bin/env python3
"""Exercise the public listing checker on valid and invalid module-level scalar constructors."""
from pathlib import Path
import subprocess
import sys
import tempfile

checker = Path(__file__).with_name("check-plain.py")
types = "demo::labels::types::"
service = "demo::labels::service::"
records = f"""pub struct {types}Word
impl core::convert::From<u32> for {types}Word
impl core::convert::From<{types}Word> for u32
pub use {types}Word
pub struct {types}Name<'a>
impl<'a> core::convert::From<&'a str> for {types}Name<'a>
impl<'a> core::convert::From<{types}Name<'a>> for &'a str
pub struct {types}Label
impl core::convert::From<&'static str> for {types}Label
impl core::convert::From<{types}Label> for &'static str
"""
word = f"pub const fn {service}word_from_le_bytes([u8; 4]) -> demo::Word"
name = f"pub const fn {service}name_literal<const N: usize>(&[u8; N]) -> {types}Name<'_>"
label = f"pub const fn {service}label_literal<const N: usize>(&'static [u8; N]) -> {types}Label"
borrowed = f"pub const fn {service}name_literal<'x, const N: usize>(&'x [u8; N]) -> {types}Name<'x>"
accepted = [word, name, label, borrowed]
rejected = [
    borrowed.replace("Name<'x>", "Name<'static>"),
    borrowed.replace("&'x [", "&["),
    borrowed.replace(service, "demo::other::service::"),
    word.replace("[u8; 4]", "[u8; 8]"),
    word.replace("demo::Word", "other::Word"),
    word.replace(service, "demo::other::service::"),
    word.replace("const fn", "fn"),
    word.replace("[u8; 4]", "[u8; 4], bool"),
    name.replace("Name<'_>", "Name<'static>"),
    label.replace("&'static [", "&["),
    label.replace(types + "Label", types + "Word"),
]
with tempfile.TemporaryDirectory() as root:
    listing = Path(root, "api.txt")
    listing.write_text(records + "\n".join(accepted) + "\n")
    subprocess.run([sys.executable, checker, root], check=True, capture_output=True)
    listing.write_text(records + "\n".join(accepted + rejected) + "\n")
    result = subprocess.run([sys.executable, checker, root], capture_output=True, text=True)
    reported = [row.split(": ", 2)[-1] for row in result.stdout.splitlines()]
    if result.returncode != 1 or reported != rejected:
        sys.exit(f"unexpected scalar constructor findings: {result.stdout}{result.stderr}")
