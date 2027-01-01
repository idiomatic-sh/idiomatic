def arm0():
    mc = parent("macro-call")
    return select.glob("**", exclude = ["**/main.rs", "**/build.rs", "**/tests/**", "**/benches/**", "main.rs", "build.rs"]).ast("ident", text = ["println", "eprintln", "print", "eprint"]).has(
        parent("name-ref").has(parent("path-segment").has(parent("path").has(mc))),
    ).no(
        ancestor(["fn", "module", "impl", "struct", "enum", "trait"]).has(child("attr").has(child("path-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "test")))))),
        ancestor(["fn", "module", "impl", "struct", "enum", "trait"]).has(child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test")))),
    ).emit(mc)

QUERY = query(arm0())
