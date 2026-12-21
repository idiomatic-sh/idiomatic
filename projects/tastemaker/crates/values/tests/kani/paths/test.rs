//! Canonical paths and traversal across the repository boundary.

use super::super::ascii;
use tastemaker_values::domain::paths::errors::PathsError;
use tastemaker_values::domain::paths::service as paths;
use tastemaker_values::domain::paths::types::{Containment, PathText, Relative, RepoPath};

/// Two bits per byte cover names, dots and both separator spellings.
const ALPHABET: &[u8; 4] = b"a./\\";

/// Successful normalization is a fixed point with no residual navigation segments.
fn check_normalization(raw: &str) {
    if let Ok(path) = paths::normalize(PathText(raw)) {
        assert_eq!(
            paths::normalize(PathText(&path.0)).as_ref(),
            Ok(&path),
            "fixed point"
        );
        assert!(!path.0.contains('\\'), "separator");
        if !path.0.is_empty() {
            for segment in path.0.split('/') {
                assert!(!matches!(segment, "" | "." | ".."), "navigation segment");
            }
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(12)]
fn normalized_paths_are_canonical() {
    let bytes = kani::any::<[u8; 5]>();
    for byte in bytes {
        kani::assume(ALPHABET.contains(&byte));
    }
    check_normalization(&ascii(bytes));
}

#[test]
fn normalization_folds_mixed_separators_and_navigation() {
    for mut code in 0..ALPHABET.len().pow(5) {
        let mut bytes = [0; 5];
        for byte in &mut bytes {
            *byte = ALPHABET[code % ALPHABET.len()];
            code /= ALPHABET.len();
        }
        check_normalization(&ascii(bytes));
    }
}

/// One parent cancels a directory. A second parent cannot cross the root.
fn check_traversal(first: u8, second: u8) {
    let base = RepoPath("a".into());
    let bytes = [b'.', b'.', first, b'.', b'.', second, b'b'];
    let child = ascii(bytes);
    assert_eq!(
        paths::join(&base, PathText(&child)),
        Err(PathsError::EscapesRoot { path: child }),
        "root escape"
    );
    let sibling = ascii([b'.', b'.', first, b'b']);
    assert_eq!(
        paths::join(&base, PathText(&sibling)),
        Ok(RepoPath("b".into())),
        "parent cancellation"
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(16)]
fn parents_cannot_escape_the_root() {
    let separator = || if kani::any() { b'/' } else { b'\\' };
    check_traversal(separator(), separator());
}

#[test]
fn mixed_separator_traversal_stops_at_root() {
    for first in *b"/\\" {
        for second in *b"/\\" {
            check_traversal(first, second);
        }
    }
}

/// A shared prefix only denotes an ancestor at a segment boundary.
fn check_boundary(directory: u8, name: u8) {
    let base = RepoPath(ascii([directory]).into());
    let child = RepoPath(ascii([directory, b'/', name]).into());
    let peer = RepoPath(ascii([directory, name]).into());
    assert_eq!(
        paths::containment(&child, &base),
        Containment::Inside,
        "child"
    );
    assert_eq!(
        paths::relative(&child, &base),
        Some(Relative(&ascii([name]))),
        "child suffix"
    );
    assert_eq!(
        paths::containment(&peer, &base),
        Containment::Outside,
        "peer"
    );
    assert_eq!(paths::relative(&peer, &base), None, "unrelated prefix");
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(5)]
fn containment_requires_a_segment_boundary() {
    let [directory, name] = kani::any::<[u8; 2]>();
    kani::assume(directory.is_ascii_lowercase() && name.is_ascii_lowercase());
    check_boundary(directory, name);
}

#[test]
fn shared_prefixes_distinguish_children_from_peers() {
    for directory in b'a'..=b'z' {
        for name in b'a'..=b'z' {
            check_boundary(directory, name);
        }
    }
}
