QUERY = query(
    [
        select.glob("**", exclude = ["src/commands/**/composition.rs", "**/commands/**/composition.rs", "**/*_test.rs", "tests/**", "**/tests/**", "benches/**", "**/benches/**", "**/connections.rs", "connections.rs"]).ast("name-ref", text = "factory"),
        select.glob(["**/connections.rs", "connections.rs"]).ast("name-ref", text = "factory").no(parent("path-segment").has(parent("path").has(parent("path").has(child("path-segment").has(child("name-ref").has(child("ident", ends_with = "Connection"))))))),
    ],
)
