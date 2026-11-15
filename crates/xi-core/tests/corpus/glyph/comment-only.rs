// A glyph in a comment is not a use.
//
// This file draws the transition arrow → and the check mark ✓ in
/* a block comment, ✗ nested /* ● deeper */ still a comment */
// prose, and a doc comment below. It prints nothing at all, so a checker
// that counted comments would report four uses where there are none.
/// Reports `x` → `y` when it succeeded (✓).
fn draws_nothing() -> usize {
  0
}
