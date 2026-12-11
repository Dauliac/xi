#!/usr/bin/env bash
set -euo pipefail
# `targets` is trailing_var_arg, so every flag has to precede the
# positional or it is captured as another target name, silently.
exec /home/juliendauliac/ghq/github.com/Dauliac/xi/target/debug/xi \
  deploy --mechanism system-manager --adopt --branch master \
  git@github.com:Dauliac/dotfiles.git
