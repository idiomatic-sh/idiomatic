load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    n = select.ast("integer")
    return n.has(n.numeric_radix.is_(10), n.numeric_value.is_(gt(9999)), n.numeric_digits.matches(not_(r"^[0-9]{1,3}(?:_[0-9]{3})+$")))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.LargeNumbers"]),
)
