QUERY = query(
    select.ast("method-call-expr").has(
        field("receiver", "macro-expr").has(child("macro-call").has(field("path", "path", text = "option_env"))),
        field("name-ref", "name-ref").has(child("ident", matches = r"^(unwrap|expect)$")),
    ),
    suppress = suppress_scoped("clippy::option_env_unwrap,clippy::correctness,clippy::all"),
)
