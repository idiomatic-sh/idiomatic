load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    s = select.ast(["integer-scalar", "string-scalar"])
    return s.has(parent("plain-scalar").has(parent(["flow-node", "block-node"]).no(child("tag")))).has(s.static_name.matches(r"^0o?[0-7]+$"))

QUERY = query(
    arm0(),
    suppress = suppress(["octal-values"]),
)
