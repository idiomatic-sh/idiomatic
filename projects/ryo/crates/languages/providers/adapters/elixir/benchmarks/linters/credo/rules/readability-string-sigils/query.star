load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    s = select.ast("string")
    return s.has(child("double-quote", matches = r"^\x22$")).has(s.string_decoded.matches(r"(?:[^\x22]*\x22){4}"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.StringSigils"]),
)
