load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    l = select.glob("**", path_matches = r"(?:^|/)test/.*_test\.exs$").line(outside = ["string", "sigil", "charlist"], matches = r"^\s*@tag :skip\s*$")
    return l.has(l.line.is_(1))

QUERY = query(
    [
        select.glob("**", path_matches = r"(?:^|/)test/.*_test\.exs$").line(outside = ["string", "sigil", "charlist"], matches = r"^\s*@tag :skip\s*$").has(prev(matches = not_(r"^\s*#"))),
        arm0(),
    ],
    suppress = suppress(["Credo.Check.Design.SkipTestWithoutComment"]),
)
