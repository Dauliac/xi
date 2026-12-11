# CASE e09  -  a 50-frame call stack terminating in a throw.
# Exists purely to measure the --show-trace explosion: the signal is one
# line, the trace is ~150. This is the case that motivates trace folding.
_ctx:
let
  descend = n: if n == 0 then throw "bottom of the stack reached" else descend (n - 1);
in
descend 50
