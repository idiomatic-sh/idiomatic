//! The standard's own tree of a file, in the language's kinds: what the shape rail of the conformance holds our tree to. The Go program
//! `tests/fixtures/standard/dump.go` writes the tree `go/parser`, `go/ast` and `go/scanner` make of each file (the nodes of `go/ast`,
//! the tokens of `go/scanner`, and the white space between the tokens, nested by the bytes they span), `output.txt` pins what it wrote,
//! and a file is found in it by its length and its hash. This reads those lines and nothing of the parser library or of our own tree.

use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::kind_bits;
use crate::fixtures::contract::{Leafness, Walked};
use ryo_language::KindBits;
use ryo_language::Offset;
use std::path::{Path, PathBuf};
use std::str::Split;
/// The start of the line that heads the block of a file.
const FILE: &str = "file ";

/// The folder of the suite of files `go/parser` refuses, held to a syntax error alone.
const REFUSED: &str = "refused";

/// The word a line of the tree starts with.
const TREE: &str = "tree ";

/// Loads the pinned Go standard dump from `tests/fixtures/standard/output.txt`.
fn load_output() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/standard/output.txt");
    let read = std::fs::read_to_string(&path);
    assert!(read.is_ok(), "failed to read {}: {read:?}", path.display());
    read.unwrap_or_default()
}

/// The 64-bit FNV-1a hash of `text`, as the Go program writes it.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The lines the Go program wrote for the file `text`: its block, after its head; none when the fixtures hold no such file.
fn block(output: &str, text: &str) -> Vec<String> {
    let head = format!("{FILE}{:016x} {}", hash(text), text.len());
    let refused = format!("{head} refused");
    output
        .lines()
        .skip_while(|line| *line != head && *line != refused)
        .skip(1)
        .take_while(|line| !line.starts_with(FILE))
        .map(str::to_owned)
        .collect()
}

/// The number of the kind the standard calls `name`; none for a name the language has no kind for.
fn number(name: &str) -> Option<KindBits> {
    syntax_types::kinds()
        .find(|kind| <&str>::from(syntax_types::kind_name(*kind)) == name)
        .map(kind_bits)
}

/// A number of a line of the Go program's output.
fn field(fields: &mut Split<'_, char>) -> u32 {
    fields
        .next()
        .and_then(|each| each.parse().ok())
        .unwrap_or_default()
}

/// Whether `go/parser` accepts a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Acceptance {
    /// It reads the file without an error.
    Accepted,
    /// It reports an error in the file.
    Refused,
    /// The fixtures hold no such file.
    Unknown,
}

/// Whether `go/parser` accepted the file `text`, as the Go program recorded it.
#[must_use = "checks whether go/parser accepted or refused the pinned file"]
pub(crate) fn acceptance(text: &str) -> Acceptance {
    let output = load_output();
    let head = format!("{FILE}{:016x} {}", hash(text), text.len());
    let refused = format!("{head} refused");
    output
        .lines()
        .find(|line| *line == head || *line == refused)
        .map_or(Acceptance::Unknown, |line| {
            if line == refused {
                Acceptance::Refused
            } else {
                Acceptance::Accepted
            }
        })
}

/// The tree the standard makes of the file `text`.
///
/// # Panics
///
/// When the fixtures hold no such file, or the Go program wrote a kind the language does not have.
#[must_use = "returns the standard go/parser tree for the pinned file"]
pub(crate) fn walked(text: &str) -> Walked {
    let output = load_output();
    let lines = block(&output, text);
    assert!(
        lines.iter().any(|line| line.starts_with(TREE)),
        "tests/fixtures/standard/output.txt has no tree for this file: run `go run standard/dump.go <files> > standard/output.txt` from tests/fixtures"
    );
    let borrowed: Vec<&str> = lines.iter().map(String::as_str).collect();
    tree(&borrowed)
}

/// The tree the lines of a block of the Go program's output make.
///
/// # Panics
///
/// When the Go program wrote a kind the language does not have.
#[must_use = "parses a standard dump block into a Walked tree"]
pub(crate) fn parsed(block_text: &str) -> Walked {
    let lines: Vec<&str> = block_text.lines().collect();
    tree(&lines)
}

/// The tree the `tree` lines among `lines` make.
fn tree(lines: &[&str]) -> Walked {
    let mut open: Vec<Walked> = Vec::new();
    for line in lines.iter().filter_map(|each| each.strip_prefix(TREE)) {
        let mut fields = line.split(' ');
        let depth = usize::try_from(field(&mut fields)).unwrap_or_default();
        let leaf = if fields.next() == Some("T") {
            Leafness::Token
        } else {
            Leafness::Node
        };
        let name = fields.next().unwrap_or_default();
        let found_kind = number(name);
        assert!(
            found_kind.is_some(),
            "the standard names a kind the language does not have: {name}"
        );
        let kind = found_kind.unwrap_or_else(|| KindBits::from(0_u16));
        let (start, end) = (field(&mut fields), field(&mut fields));
        while open.len() > depth {
            if let Some(done) = open.pop()
                && let Some(parent) = open.last_mut()
            {
                parent.children.push(done);
            }
        }
        open.push(Walked {
            kind,
            leaf,
            start: Offset::from(start),
            end: Offset::from(end),
            children: Vec::new(),
        });
    }
    while open.len() > 1 {
        if let Some(done) = open.pop()
            && let Some(parent) = open.last_mut()
        {
            parent.children.push(done);
        }
    }
    open.pop().unwrap_or(Walked {
        kind: KindBits::from(0_u16),
        leaf: Leafness::Node,
        start: Offset::from(0_u32),
        end: Offset::from(0_u32),
        children: Vec::new(),
    })
}

/// The name of the kind a number stands for.
fn named(bits: KindBits) -> &'static str {
    <&str>::from(syntax_types::kind_name(syntax_types::kind_of(bits)))
}

/// What differs between our tree and the standard's, the first place found; nothing when they agree.
fn difference(ours: &Walked, theirs: &Walked, path: &str) -> Option<String> {
    if (ours.kind, ours.leaf, ours.start, ours.end)
        != (theirs.kind, theirs.leaf, theirs.start, theirs.end)
    {
        return Some(format!(
            "{path}: we have {} at {}..{}, the standard has {} at {}..{}",
            named(ours.kind),
            u32::from(ours.start),
            u32::from(ours.end),
            named(theirs.kind),
            u32::from(theirs.start),
            u32::from(theirs.end)
        ));
    }
    if ours.children.len() != theirs.children.len() {
        return Some(format!(
            "{path}: we nest {} elements under {}, the standard nests {}",
            ours.children.len(),
            named(ours.kind),
            theirs.children.len()
        ));
    }
    ours.children
        .iter()
        .zip(&theirs.children)
        .enumerate()
        .find_map(|(place, (left, right))| difference(left, right, &format!("{path}/{place}")))
}

/// What differs between our tree and the standard's, the first place found; nothing when they agree.
#[must_use = "compares our tree against the standard tree and reports the first difference"]
pub(crate) fn differs(ours: &Walked, theirs: &Walked) -> Option<String> {
    difference(ours, theirs, "root")
}

/// The paths of the files below `fixtures` that `go/parser` refuses and whose partial tree the language does not reproduce.
#[must_use = "lists every refused Go fixture file under tests/fixtures/suite/refused"]
pub(crate) fn refused_files(fixtures: &Path) -> Vec<PathBuf> {
    let dir = fixtures.join("suite/refused");
    let entries = std::fs::read_dir(&dir);
    assert!(
        entries.is_ok(),
        "a folder of the fixtures is read ({}): {entries:?}",
        dir.display()
    );
    let mut found = Vec::new();
    if let Ok(read) = entries {
        for entry_res in read {
            assert!(
                entry_res.is_ok(),
                "an entry of a folder of the fixtures is read: {entry_res:?}"
            );
            if let Ok(entry) = entry_res {
                let path = entry.path();
                if path.extension().is_some_and(|each| each == "go") {
                    found.push(path);
                }
            }
        }
    }
    found.sort();
    found
}

/// Appends subdirectories (excluding `refused`) to `folders` and `.go` files to `found`.
fn scan_pinned_dir(folder: &Path, folders: &mut Vec<PathBuf>, found: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(folder);
    assert!(
        entries.is_ok(),
        "a folder of the fixtures is read ({}): {entries:?}",
        folder.display()
    );
    let Ok(read) = entries else {
        return;
    };
    for entry_res in read {
        assert!(
            entry_res.is_ok(),
            "an entry of a folder of the fixtures is read: {entry_res:?}"
        );
        let Ok(entry) = entry_res else {
            continue;
        };
        let path = entry.path();
        if path.is_dir() && !path.ends_with(REFUSED) {
            folders.push(path);
        } else if path.extension().is_some_and(|each| each == "go") {
            found.push(path);
        } else {
            // Non-Go files and refused directories are skipped.
        }
    }
}

/// The paths of the files below `fixtures` whose tree is pinned: every relation's input, every file of the corpus and of the suite.
#[must_use = "lists every pinned Go fixture file across relations, corpus, and suite"]
pub(crate) fn pinned(fixtures: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![
        fixtures.join("relations"),
        fixtures.join("corpus"),
        fixtures.join("suite"),
    ];
    while let Some(folder) = folders.pop() {
        scan_pinned_dir(&folder, &mut folders, &mut found);
    }
    found.sort();
    found
}
