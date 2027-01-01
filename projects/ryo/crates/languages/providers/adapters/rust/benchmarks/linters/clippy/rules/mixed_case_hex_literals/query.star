QUERY = query(
    select.ast("int-number", matches = r"^0x[0-9a-fA-F_]*(?:[a-f][0-9a-fA-F_]*[A-F]|[A-F][0-9a-fA-F_]*[a-f])").no(ancestor(["macro-rules", "macro-def", "attr"])),
    suppress = suppress_scoped("clippy::mixed_case_hex_literals,clippy::style,clippy::all"),
)
