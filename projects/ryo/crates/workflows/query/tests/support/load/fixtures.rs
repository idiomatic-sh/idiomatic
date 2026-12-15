//! Real loader inputs shared by the adapter contract and the load replay.

/// Translate only the descriptors defined by the corpus fixture format.
pub(crate) fn real_ryoql_for_rule(descriptor: &str) -> Option<&'static str> {
    match descriptor {
        "???" => Some("let broken = ???;"),
        "cross_file" => Some(
            "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
        ),
        "filesystem.line-count" => Some(
            "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
        ),
        _ => None,
    }
}
