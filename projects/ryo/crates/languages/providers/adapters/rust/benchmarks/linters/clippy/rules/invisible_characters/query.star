QUERY = query(
    select.ast(["string", "char"], matches = r"[\u{200B}\u{AD}\u{2060}]").no(ancestor(["macro-rules", "macro-def", "attr"])),
    suppress = suppress_scoped("clippy::invisible_characters,clippy::correctness,clippy::all"),
)
