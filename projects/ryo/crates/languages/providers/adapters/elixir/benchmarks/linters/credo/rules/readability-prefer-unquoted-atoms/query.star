load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    a = select.ast("quoted-atom")
    return a.has(a.string_decoded.matches(r"^[a-z_][a-zA-Z0-9_@]*[?!]?$"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.PreferUnquotedAtoms"]),
)
