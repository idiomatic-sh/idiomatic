load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    s = select.ast(["float-scalar", "string-scalar"])
    return s.has(parent("plain-scalar").has(parent(["flow-node", "block-node"]).no(child("tag")))).has(s.static_name.matches(r"^(?:[-+]?\.[0-9]+(?:[eE][-+]?[0-9]+)?|[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$"))

QUERY = query(
    arm0(),
    suppress = suppress(["float-values"]),
)
