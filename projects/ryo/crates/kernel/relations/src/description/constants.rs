//! Canonical wire spellings for the closed [`super::schema::FlowOperator`] vocabulary.

/// Empty operator spelling for [`super::schema::FlowOperator::Absent`].
pub(super) const OP_ABSENT: &str = "";
/// Logical OR (`||`).
pub(super) const OP_LOGICAL_OR: &str = "||";
/// Logical AND (`&&`).
pub(super) const OP_LOGICAL_AND: &str = "&&";
/// Nullish coalescing (`??`).
pub(super) const OP_NULLISH_COALESCING: &str = "??";
/// Abstract equality (`==`).
pub(super) const OP_EQUAL: &str = "==";
/// Abstract inequality (`!=`).
pub(super) const OP_NOT_EQUAL: &str = "!=";
/// Strict equality (`===`).
pub(super) const OP_STRICT_EQUAL: &str = "===";
/// Strict inequality (`!==`).
pub(super) const OP_STRICT_NOT_EQUAL: &str = "!==";
/// Less than (`<`).
pub(super) const OP_LESS: &str = "<";
/// Less than or equal (`<=`).
pub(super) const OP_LESS_EQUAL: &str = "<=";
/// Greater than (`>`).
pub(super) const OP_GREATER: &str = ">";
/// Greater than or equal (`>=`).
pub(super) const OP_GREATER_EQUAL: &str = ">=";
/// Addition or unary plus (`+`).
pub(super) const OP_ADD: &str = "+";
/// Subtraction or unary negation (`-`).
pub(super) const OP_SUB: &str = "-";
/// Multiplication (`*`).
pub(super) const OP_MUL: &str = "*";
/// Division (`/`).
pub(super) const OP_DIV: &str = "/";
/// Remainder (`%`).
pub(super) const OP_REM: &str = "%";
/// Exponentiation (`**`).
pub(super) const OP_EXP: &str = "**";
/// Bitwise AND (`&`).
pub(super) const OP_BIT_AND: &str = "&";
/// Bitwise OR (`|`).
pub(super) const OP_BIT_OR: &str = "|";
/// Bitwise XOR (`^`).
pub(super) const OP_BIT_XOR: &str = "^";
/// Bitwise left shift (`<<`).
pub(super) const OP_SHIFT_LEFT: &str = "<<";
/// Arithmetic right shift (`>>`).
pub(super) const OP_SHIFT_RIGHT: &str = ">>";
/// Logical right shift (`>>>`).
pub(super) const OP_UNSIGNED_SHIFT_RIGHT: &str = ">>>";
/// Membership test (`in`).
pub(super) const OP_IN: &str = "in";
/// Instance check (`instanceof`).
pub(super) const OP_INSTANCEOF: &str = "instanceof";
/// Plain assignment (`=`).
pub(super) const OP_ASSIGN: &str = "=";
/// Addition assignment (`+=`).
pub(super) const OP_ADD_ASSIGN: &str = "+=";
/// Subtraction assignment (`-=`).
pub(super) const OP_SUB_ASSIGN: &str = "-=";
/// Multiplication assignment (`*=`).
pub(super) const OP_MUL_ASSIGN: &str = "*=";
/// Division assignment (`/=`).
pub(super) const OP_DIV_ASSIGN: &str = "/=";
/// Remainder assignment (`%=`).
pub(super) const OP_REM_ASSIGN: &str = "%=";
/// Exponentiation assignment (`**=`).
pub(super) const OP_EXP_ASSIGN: &str = "**=";
/// Left-shift assignment (`<<=`).
pub(super) const OP_SHIFT_LEFT_ASSIGN: &str = "<<=";
/// Arithmetic right-shift assignment (`>>=`).
pub(super) const OP_SHIFT_RIGHT_ASSIGN: &str = ">>=";
/// Logical right-shift assignment (`>>>=`).
pub(super) const OP_UNSIGNED_SHIFT_RIGHT_ASSIGN: &str = ">>>=";
/// Bitwise AND assignment (`&=`).
pub(super) const OP_BIT_AND_ASSIGN: &str = "&=";
/// Bitwise OR assignment (`|=`).
pub(super) const OP_BIT_OR_ASSIGN: &str = "|=";
/// Bitwise XOR assignment (`^=`).
pub(super) const OP_BIT_XOR_ASSIGN: &str = "^=";
/// Logical OR assignment (`||=`).
pub(super) const OP_LOGICAL_OR_ASSIGN: &str = "||=";
/// Logical AND assignment (`&&=`).
pub(super) const OP_LOGICAL_AND_ASSIGN: &str = "&&=";
/// Nullish coalescing assignment (`??=`).
pub(super) const OP_NULLISH_COALESCING_ASSIGN: &str = "??=";
/// Logical negation (`!`).
pub(super) const OP_NOT: &str = "!";
/// Bitwise negation (`~`).
pub(super) const OP_BIT_NOT: &str = "~";
/// Type query (`typeof`).
pub(super) const OP_TYPEOF: &str = "typeof";
/// Void evaluation (`void`).
pub(super) const OP_VOID: &str = "void";
/// Property deletion (`delete`).
pub(super) const OP_DELETE: &str = "delete";
/// Increment (`++`).
pub(super) const OP_INCREMENT: &str = "++";
/// Decrement (`--`).
pub(super) const OP_DECREMENT: &str = "--";
