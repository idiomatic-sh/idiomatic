QUERY = query(
    select.ast("slice-pat").has(child("ident-pat").has(child("at"), child("rest-pat"))).count(child(), 1),
    suppress = suppress_scoped("clippy::redundant_at_rest_pattern,clippy::complexity,clippy::all"),
)
