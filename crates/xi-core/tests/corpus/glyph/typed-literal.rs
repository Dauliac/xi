// A governed glyph typed at a call site instead of named.
//
// The table has a row for the transition arrow, and this surface prints
// the character rather than the constant. That is exactly what task 14.5
// replaces, and what the checker has to see.
fn report(from: &str, to: &str) -> String {
  format!("{from} → {to}")
}
