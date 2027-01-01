load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    s = select.ast("string-scalar")
    container = parent(["flow-node", "block-node"])
    return s.has(parent("plain-scalar").has(container.no(child("tag"), parent("flow-mapping"), parent(["block-mapping-pair", "flow-pair"]).has(field("key", ["flow-node", "block-node"], start = container.start, end = container.end))))).has(s.static_name.is_(not_(["y", "Y", "yes", "Yes", "YES", "n", "N", "no", "No", "NO", "on", "On", "ON", "off", "Off", "OFF", "<<", "="])))

QUERY = query(
    arm0(),
    suppress = suppress(["quoted-strings"]),
)
