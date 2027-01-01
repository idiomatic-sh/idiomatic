def unless_in_not():
    cc = contains("cfg-composite")
    return select.ast("cfg-composite").has(child("ident", text = "not"), cc).emit(cc)

QUERY = query(
    [
        select.ast("cfg-composite").has(child("ident", matches = r"^(?:any|all)$")).no(ancestor("cfg-attr-meta")).count(child(["cfg-atom", "cfg-composite"]), 1),
        select.ast("cfg-composite").has(child("ident", text = "all")).no(ancestor("cfg-attr-meta")).count(child(["cfg-atom", "cfg-composite"]), 0),
    ],
    unless = unless_in_not(),
    suppress = suppress_scoped("clippy::non_minimal_cfg,clippy::style,clippy::all"),
)
