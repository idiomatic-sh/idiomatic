def arm0():
    head = child(["visibility", "struct-kw", "union-kw"])
    tail = child(["record-field-list", "semicolon"])
    return select.ast(["struct", "union"]).has(head.first(), child("attr").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "repr"))).no(child("path")), child("token-tree").has(child("ident", text = "packed")))), tail.last()).no(child("attr").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "repr"))).no(child("path")), child("token-tree").has(child("ident", matches = r"^(C|Rust)$"))))).emit(head).span(head, tail)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::repr_packed_without_abi,clippy::suspicious,clippy::all"),
)
