QUERY = query(
    select.ast("ident-pat").has(child("at"), child("wildcard-pat")),
    suppress = suppress_scoped("clippy::redundant_pattern,clippy::style,clippy::all"),
)
