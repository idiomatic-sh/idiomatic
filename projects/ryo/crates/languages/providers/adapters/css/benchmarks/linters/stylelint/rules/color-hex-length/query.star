load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    h = select.ast("hash-token")
    return h.has(ancestor("declaration")).has(h.static_name.matches(r"(?i)^(?:00|11|22|33|44|55|66|77|88|99|aa|bb|cc|dd|ee|ff){3,4}$"))

QUERY = query(
    arm0(),
    suppress = suppress(["color-hex-length"]),
)
