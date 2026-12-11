// A non-ASCII literal with no row in the table at all.
//
// U+2039 and U+203A are in no row, so a surface printing them has
// invented vocabulary. The comment may name the code points freely; only
// the literal below counts.
fn quote(text: &str) -> String {
  format!("‹{text}›")
}
