QUERY = query(
    select.ast("int-number", matches = r"^0[0-9_]*[1-9][0-9_]*(?:[iu](?:8|16|32|64|128|size))?$").no(ancestor(["macro-rules", "macro-def", "attr"])),
    suppress = suppress_scoped("clippy::zero_prefixed_literal,clippy::complexity,clippy::all"),
)
