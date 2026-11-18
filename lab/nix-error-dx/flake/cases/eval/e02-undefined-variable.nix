# CASE e02  -  undefined variable.
# Real-world trigger: forgetting to add an argument to the function header,
# or a `with` that does not bring in what you thought it did.
_ctx:
let
  greeting = "hello";
in
"${greeting} ${recipient}"
