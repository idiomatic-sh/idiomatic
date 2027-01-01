def arm0():
    b = child("ident")
    a = prior("ident", text = "clippy")
    return select.ast("attr").has(child("cfg-attr-meta").has(child("cfg-atom", text = "clippy")).count(child(["path-meta", "token-tree-meta", "key-value-meta", "unsafe-meta", "cfg-meta", "cfg-attr-meta"]), 1), child("cfg-attr-meta").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = r"^(allow|warn|deny|expect|forbid)$")))), child("token-tree").has(b.has(prior("colon").has(prev("colon").has(a))).first(), child("ident", matches = not_(r"^clippy$")).has(prior(["l-paren", "comma"])))))).emit(a).span(a, b)

QUERY = query(
    [
        select.ast("attr").has(child("cfg-attr-meta").has(child("cfg-atom", text = "clippy")).count(child(["path-meta", "token-tree-meta", "key-value-meta", "unsafe-meta", "cfg-meta", "cfg-attr-meta"]), 1), child("cfg-attr-meta").has(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = r"^(allow|warn|deny|expect|forbid)$")))), child("token-tree").has(child("ident").has(prior("colon").has(prev("colon").has(prior("ident", text = "clippy"))))).no(child("ident", matches = not_(r"^clippy$")).has(prior(["l-paren", "comma"])))))),
        arm0(),
    ],
    suppress = suppress_scoped("clippy::unnecessary_clippy_cfg,clippy::suspicious,clippy::all"),
)
