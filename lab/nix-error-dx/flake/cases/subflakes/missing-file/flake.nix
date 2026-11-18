{
  description = "CASE f04  -  a flake that imports a file which is not in its source";

  # No inputs: keeps the case about source copying, nothing else.
  outputs = _: {
    # `settings.nix` is NOT present in this directory.
    #
    # This is the reproducible stand-in for the single most notorious flake
    # papercut: a file that exists in your working tree but is untracked by
    # git, so it never reaches the store copy. The error text is identical;
    # only the cause differs. Note what the message shows you  -  a STORE
    # PATH, not the repo-relative path you actually edit.
    value = import ./settings.nix;
  };
}
