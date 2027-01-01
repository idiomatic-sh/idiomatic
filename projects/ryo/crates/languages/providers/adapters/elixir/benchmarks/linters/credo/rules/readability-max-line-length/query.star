load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    l = select.line(outside = ["string", "sigil"], matches = not_([r"^\s*(?:def|defp|defmacro|defmacrop|defmodule|defprotocol|defimpl)\b", r"\x22", r"https?://"]))
    return l.has(char_len(l.text).is_(gt(120)))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.MaxLineLength"]),
)
