DIRECTIVE = r"(?s)^\s*#\s*(?P<file>HLINT\s+ignore\s+\x22|ANN\s+module\s+\x22HLint:\s*ignore\s+)(?P<list>[^\x22]+)\x22\s*#\s*$"
ENTRY = r"(?P<name>.+)"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
