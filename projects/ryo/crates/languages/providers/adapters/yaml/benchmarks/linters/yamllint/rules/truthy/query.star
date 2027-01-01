load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    s = select.ast(["boolean-scalar", "string-scalar"])
    return s.has(parent("plain-scalar").has(parent(["flow-node", "block-node"]).no(child("tag")))).has(s.static_name.is_(["TRUE", "True", "FALSE", "False"]))

def arm1():
    s = select.ast(["boolean-scalar", "string-scalar"])
    return s.has(parent("plain-scalar").has(parent(["flow-node", "block-node"]).no(child("tag"))), ancestor("document").no(child("yaml-directive").has(child("yaml-version", text = "1.2")))).has(s.static_name.is_(["YES", "Yes", "yes", "NO", "No", "no", "ON", "On", "on", "OFF", "Off", "off"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["truthy"]),
)
