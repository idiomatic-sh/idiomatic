QUERY = query(
    select.glob(["src/**/*.rs", "**/src/**/*.rs"], exclude = ["**/*_test.rs", "**/test.rs", "**/*_test/**", "**/tests/**", "**/benches/**", "**/fixtures.rs", "**/fixtures/**"]).ast("dyn-trait-type"),
)
