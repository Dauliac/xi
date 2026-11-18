# CASE e12  -  unbounded self-recursion (call-depth exhaustion).
# Distinct from e05: this one blows the evaluator's own limit rather than
# tripping the thunk-cycle detector. Different message, same user confusion.
_ctx:
let
  spin = n: spin (n + 1);
in
spin 0
