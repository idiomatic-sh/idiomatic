load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.glob("**", path_matches = r"(?:^|/)test/.*_test\.ex$").contents(),
    suppress = suppress(["Credo.Check.Warning.WrongTestFileExtension"]),
)
