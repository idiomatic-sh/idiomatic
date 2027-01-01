QUERY = query(
    select.ast("comment", matches = r"^(?://!|///(?:[^/]|$)|/\*!|/\*\*(?:[^*]|$))", capture = r"(\t+)"),
    suppress = suppress_scoped("clippy::tabs_in_doc_comments,clippy::style,clippy::all"),
)
