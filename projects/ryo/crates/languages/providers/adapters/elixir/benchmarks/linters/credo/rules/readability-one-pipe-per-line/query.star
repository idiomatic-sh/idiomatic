load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    l1 = field("left")
    mid = field("right")
    r2 = field("right")
    return select.ast("binary-operator", op = "|>").has(field("left", "binary-operator", op = "|>").has(l1, mid), r2).has(l1.end_line.is_(mid.line), mid.end_line.is_(r2.line))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.OnePipePerLine"]),
)
