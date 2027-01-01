def arm0():
    d = child("comment", matches = r"^(?://[/!]|/\*[*!]\s*\*/)\s*$")
    z = child("comment", matches = r"^(?://[/!]|/\*[*!]\s*\*/)\s*$")
    c = child("comment", matches = r"^(?://[/!]|/\*[*!])")
    return select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call", "record-field", "tuple-field", "variant", "source-file", "stmt-list", "item-list", "assoc-item-list"]).has(d.first(), z.last()).no(c.has(c.text.matches(not_(r"^(?://[/!]|/\*[*!]\s*\*/)\s*$"))), child("attr").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), child("token-tree").has(child("ident", text = "hidden")).no(child("eq")))), child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), contains("string", matches = not_(r"^\x22(?:\s|\\[nrt])*\x22$")))), child(["item-list", "assoc-item-list"]).has(child("comment", matches = r"^(?://!|/\*!)\s*\w")), child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path"))))).emit(d).span(d, z)

def arm1():
    d = child("comment", matches = r"^(?://[/!]|/\*[*!]\s*\*/)\s*$")
    z = contains("string", matches = r"^\x22(?:\s|\\[nrt])*\x22$")
    c = child("comment", matches = r"^(?://[/!]|/\*[*!])")
    return select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call", "record-field", "tuple-field", "variant", "source-file", "stmt-list", "item-list", "assoc-item-list"]).has(d.first(), child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), z)).last()).no(c.has(c.text.matches(not_(r"^(?://[/!]|/\*[*!]\s*\*/)\s*$"))), child("attr").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), child("token-tree").has(child("ident", text = "hidden")).no(child("eq")))), child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), contains("string", matches = not_(r"^\x22(?:\s|\\[nrt])*\x22$")))), child(["item-list", "assoc-item-list"]).has(child("comment", matches = r"^(?://!|/\*!)\s*\w"))).emit(d).span(d, z)

def arm2():
    n = contains("string", matches = r"^\x22(?:\s|\\[nrt])*\x22$")
    z = contains("string", matches = r"^\x22(?:\s|\\[nrt])*\x22$")
    c = child("comment", matches = r"^(?://[/!]|/\*[*!])")
    return select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call", "record-field", "tuple-field", "variant", "source-file", "stmt-list", "item-list", "assoc-item-list"]).has(child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), n)).first(), child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), z)).last()).no(c.has(c.text.matches(not_(r"^(?://[/!]|/\*[*!]\s*\*/)\s*$"))), child("attr").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), child("token-tree").has(child("ident", text = "hidden")).no(child("eq")))), child("attr").has(child("key-value-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "doc"))).no(child("path")), contains("string", matches = not_(r"^\x22(?:\s|\\[nrt])*\x22$")))), child(["item-list", "assoc-item-list"]).has(child("comment", matches = r"^(?://!|/\*!)\s*\w")), child("comment", matches = r"^(?://[/!]|/\*[*!]\s*\*/)\s*$")).emit(n).span(n, z)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress_scoped("clippy::empty_docs,clippy::suspicious,clippy::all"),
)
