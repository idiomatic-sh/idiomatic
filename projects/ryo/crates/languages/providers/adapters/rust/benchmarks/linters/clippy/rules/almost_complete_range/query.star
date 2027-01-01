QUERY = query(
    [
        select.ast(["range-expr", "range-pat"]).has(child("dot2"), field("start", ["literal", "literal-pat"], through = ("paren-expr", "expr")).has(contains(["char", "byte"], matches = r"^b?'(?:a|\\x61|\\u\{[0_]*6_*1_*\})'$")), field("end", ["literal", "literal-pat"], through = ("paren-expr", "expr")).has(contains(["char", "byte"], matches = r"^b?'(?:z|\\x7[aA]|\\u\{[0_]*7_*[aA]_*\})'$"))),
        select.ast(["range-expr", "range-pat"]).has(child("dot2"), field("start", ["literal", "literal-pat"], through = ("paren-expr", "expr")).has(contains(["char", "byte"], matches = r"^b?'(?:A|\\x41|\\u\{[0_]*4_*1_*\})'$")), field("end", ["literal", "literal-pat"], through = ("paren-expr", "expr")).has(contains(["char", "byte"], matches = r"^b?'(?:Z|\\x5[aA]|\\u\{[0_]*5_*[aA]_*\})'$"))),
        select.ast(["range-expr", "range-pat"]).has(child("dot2"), field("start", ["literal", "literal-pat"], through = ("paren-expr", "expr")).has(contains(["char", "byte"], matches = r"^b?'(?:0|\\x30|\\u\{[0_]*3_*0_*\})'$")), field("end", ["literal", "literal-pat"], through = ("paren-expr", "expr")).has(contains(["char", "byte"], matches = r"^b?'(?:9|\\x39|\\u\{[0_]*3_*9_*\})'$"))),
    ],
    suppress = suppress_scoped("clippy::almost_complete_range,clippy::suspicious,clippy::all"),
)
