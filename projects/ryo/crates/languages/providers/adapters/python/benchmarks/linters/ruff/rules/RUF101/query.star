INLINE_PREFIX = r"^#[^\S\r\n]*(?:(?:[^nN#\s][^#\r\n]*|[nN](?:[^oO#\r\n][^#\r\n]*|$)|[nN][oO](?:[^qQ#\r\n][^#\r\n]*|$)|[nN][oO][qQ](?:[^aA#\r\n][^#\r\n]*|$))?(?:#[^\S\r\n]*(?:[^nN#\s][^#\r\n]*|[nN](?:[^oO#\r\n][^#\r\n]*|$)|[nN][oO](?:[^qQ#\r\n][^#\r\n]*|$)|[nN][oO][qQ](?:[^aA#\r\n][^#\r\n]*|$))?)*#[^\S\r\n]*)?(?i:noqa)[^\S\r\n]*:"
FILE_PREFIX = r"^#[^\S\r\n]*(?:(?:[^rf#\s][^#\r\n]*|r(?:[^u#\r\n][^#\r\n]*|$)|ru(?:[^f#\r\n][^#\r\n]*|$)|ruf(?:[^f#\r\n][^#\r\n]*|$)|ruff(?:[^\S\r\n]*[^:#\s][^#\r\n]*|[^\S\r\n]*$)|f(?:[^l#\r\n][^#\r\n]*|$)|fl(?:[^a#\r\n][^#\r\n]*|$)|fla(?:[^k#\r\n][^#\r\n]*|$)|flak(?:[^e#\r\n][^#\r\n]*|$)|flake(?:[^8#\r\n][^#\r\n]*|$)|flake8(?:[^\S\r\n]*[^:#\s][^#\r\n]*|[^\S\r\n]*$))?(?:#[^\S\r\n]*(?:[^rf#\s][^#\r\n]*|r(?:[^u#\r\n][^#\r\n]*|$)|ru(?:[^f#\r\n][^#\r\n]*|$)|ruf(?:[^f#\r\n][^#\r\n]*|$)|ruff(?:[^\S\r\n]*[^:#\s][^#\r\n]*|[^\S\r\n]*$)|f(?:[^l#\r\n][^#\r\n]*|$)|fl(?:[^a#\r\n][^#\r\n]*|$)|fla(?:[^k#\r\n][^#\r\n]*|$)|flak(?:[^e#\r\n][^#\r\n]*|$)|flake(?:[^8#\r\n][^#\r\n]*|$)|flake8(?:[^\S\r\n]*[^:#\s][^#\r\n]*|[^\S\r\n]*$))?)*#[^\S\r\n]*)?(?:ruff|flake8)[^\S\r\n]*:[^\S\r\n]*(?i:noqa)[^\S\r\n]*:"
TAIL_MATCH = r"(?:[^\S\r\n]|,)*(?:[A-Z]+[0-9]+)+(?:(?:[^\S\r\n]*,(?:[^\S\r\n]*,)*[^\S\r\n]*|[^\S\r\n]+)(?:[A-Z]+[0-9]+)+)*(?:(?:[^\S\r\n]|,)*$|(?:[^\S\r\n]|,)*#.*|(?:[^\S\r\n]*,[^\S\r\n]*|[^\S\r\n]+)(?:[^A-Z,\s].*|[A-Z]+(?:$|[^A-Z0-9].*)))$"
CAP_MID = r"|#.*$|(?:[^A-Z0-9,\s#]|[A-Z]+(?:$|[^A-Z0-9])).*$|"
FILE_NOQA_COMMENT_RE = r"^#[^\S\r\n]*(?:ruff|flake8)[^\S\r\n]*:[^\S\r\n]*(?i:noqa)(?:[^\S\r\n]*$|[^\S\r\n]*#.*|[^\S\r\n]*:(?:[^\S\r\n]|,)*(?:[A-Z]+[0-9]+(?:[^\S\r\n]|,)*)*\bRUF101\b)"
DEPRECATED_PREFIXES = r"(?:TRIO1|PDV0|PDV9|IC0|C9|I2|M0|R5|T[012]|U0|PGH00[12]|PIE802|RUF0(?:04|11|25|35)|SIM111|TCH0|TRY(?:200|302)|TYP001|PLR1701|PLW01(?:17|30))"
INLINE_NOQA_FAST = r"(?i:noqa)[^\S\r\n]*:[^\r\n]*" + DEPRECATED_PREFIXES
FILE_NOQA_FAST = r"(?:ruff|flake8)[^\S\r\n]*:[^\S\r\n]*(?i:noqa)[^\S\r\n]*:[^\r\n]*" + DEPRECATED_PREFIXES

CAP_GROUPS = [
    r"[A-Z]+[0-9]{2,}|(TRIO1|PDV0|PDV9|IC0|C9|I2|M0|R5|T1|T2|U0)|[A-Z]+[0-9]+",
    r"[A-Z]+[0-9]{3,}|(TRIO10|TRIO11|PDV01|PDV90|IC00|I25|R50|U00|U01)|[A-Z]+[0-9]+",
    r"[A-Z]+[0-9]{4,}|(TRIO100|TRIO105|TRIO109|TRIO110|TRIO115|PDV002|PDV003|PDV004|PDV007|PDV008|PDV009|PDV010|PDV011|PDV012|PDV013|PDV015|PDV901|PGH001|PGH002|PIE802|RUF004|RUF011|RUF025|RUF035|SIM111|TCH001|TCH002|TCH003|TCH004|TCH005|TCH006|TCH010|TRY200|TRY302|TYP001|IC001|IC002|IC003|IC004|I252|M001|R501|R502|R503|R504|R505|R506|R507|R508|T001|T002|T003|T004|U001|U003|U004|U005|U006|U007|U008|U009|U010|U011|U012|U013|U014|U015|U016|U017|U019)|[A-Z]+[0-9]+",
    r"[A-Z]+[0-9]{5,}|(PLR1701|PLW0117|PLW0130)|[A-Z]+[0-9]+",
]

def inline_arm(cg):
    f = select.contents(matches = INLINE_NOQA_FAST)
    c = contains("comment", matches = INLINE_PREFIX + TAIL_MATCH, capture = INLINE_PREFIX + CAP_MID + cg)
    return f.has(c).no(
        contains("comment", line_head = True, matches = FILE_NOQA_COMMENT_RE),
    ).emit(c)

def file_arm(cg):
    f = select.contents(matches = FILE_NOQA_FAST)
    c = contains("comment", matches = FILE_PREFIX + TAIL_MATCH, line_head = True, capture = FILE_PREFIX + CAP_MID + cg)
    return f.has(c).no(
        contains("comment", line_head = True, matches = FILE_NOQA_COMMENT_RE),
    ).emit(c)

QUERY = query(
    [inline_arm(cg) for cg in CAP_GROUPS] + [file_arm(cg) for cg in CAP_GROUPS],
)
