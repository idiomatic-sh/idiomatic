load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    a = child("alias")
    return select.glob("**", path_matches = r"(?:^|/)test/.*_test\.exs$").ast("call").has(field("target", "identifier", static_name = "use"), child("arguments").has(a.has(a.static_name.matches(r"(?:^|\.)Case$")).no(prior())).no(child("keywords").has(child("pair", static_name = "async"))))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Refactor.PassAsyncInTestCases"]),
)
