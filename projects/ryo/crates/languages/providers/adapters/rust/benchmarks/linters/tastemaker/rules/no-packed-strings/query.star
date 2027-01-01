FMT_MACROS = ["format", "write", "writeln", "format_args"]
PACKED_RE = r"^r?#*\x22\{[^}]*\}(?:[:;#=|,]|\\t)\{[^}]*\}"

def arm0():
    s = select.ast("string", matches = PACKED_RE)
    return s.has(
        s.text.matches(not_(r" ")),
        parent("token-tree").has(
            parent("macro-call").has(
                child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = FMT_MACROS)))),
                nearest(["record-expr-field", "let-stmt"]).no(child("let-kw")),
            )
        ),
    )

def arm1():
    s = select.ast("string", matches = PACKED_RE)
    return s.has(
        s.text.matches(not_(r" ")),
        parent("token-tree").has(
            parent("macro-call").has(
                child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = FMT_MACROS)))),
                nearest(["call-expr", "let-stmt"]).has(
                    child("path-expr").has(
                        child("path").has(
                            child("path-segment").has(
                                child("name-ref").has(
                                    child("ident", matches = r"^[A-Z]", text = not_(["Some", "Ok", "Err"])).first(),
                                ).first(),
                            ).first(),
                        ).first(),
                    ).first(),
                ),
            )
        ),
    )

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
