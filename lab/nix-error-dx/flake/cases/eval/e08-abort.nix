# CASE e08  -  builtins.abort.
# Differs from throw: abort is not catchable by tryEval and is rendered
# with a different prefix. Probes whether the distinction survives to the UI.
_ctx: abort "internal invariant violated: generation index went backwards (42 -> 41)"
