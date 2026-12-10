//! Delimiters and scheme characters used while resolving link targets.

/// Empty directory prefix used when a source file sits at repository root.
pub(super) const EMPTY: &str = "";

/// Character opening a fragment identifier.
pub(super) const FRAGMENT: char = '#';

/// Character opening a query string.
pub(super) const QUERY: char = '?';

/// Path segment separator.
pub(super) const SEPARATOR: char = '/';

/// Prefix indicating a scheme-relative host authority.
pub(super) const HOST: &str = "//";

/// Path segment staying in the current directory.
pub(super) const HERE: &str = ".";

/// Path segment ascending to the parent directory.
pub(super) const UP: &str = "..";

/// Character terminating a URI scheme prefix.
pub(super) const SCHEME_END: char = ':';

/// Non-alphanumeric characters permitted inside a URI scheme after its leading ASCII letter.
pub(super) const SCHEME_CHARACTERS: [char; 3] = ['+', '.', '-'];
