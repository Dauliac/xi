#!/usr/bin/env bash
set -euo pipefail
exec /home/juliendauliac/ghq/github.com/Dauliac/xi/target/debug/xi \
  deploy --mechanism system-manager --adopt git@github.com:Dauliac/dotfiles.git --branch master
