// A glyph smuggled past the literal view as an escape.
//
// `crates/xtask/src/inventory/rules.rs` names this blind spot: the lexer
// keeps the escape's ASCII text, so this counts zero in the glyph class
// while printing U+2713 at runtime. The checker has to catch it by its
// escape, not by its character.
fn tick() -> &'static str {
  "\u{2713}"
}
