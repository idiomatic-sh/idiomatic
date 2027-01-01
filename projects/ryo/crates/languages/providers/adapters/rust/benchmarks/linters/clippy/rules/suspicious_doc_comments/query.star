def arm0():
    marker = child("comment", matches = r"^(?:///!|/\*\*!)")
    b = child("comment", matches = r"^(?:///!|/\*\*!)")
    return select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call"]).has(marker.first(), b.last()).emit(marker).span(marker, b)

def arm1():
    marker = child("comment", matches = r"^(?:///!|/\*\*!)")
    b = child("comment", matches = r"^(?:///!|/\*\*!)")
    return select.ast(["record-field", "tuple-field", "variant"]).has(marker.first(), b.last()).emit(marker).span(marker, b)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::suspicious_doc_comments,clippy::suspicious,clippy::all"),
)
