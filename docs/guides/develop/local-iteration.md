# How to Iterate on Your Config Without a Push Round-Trip

Use this while actively editing your config: point xi at your local checkout as
the remote itself, so an activation picks up every commit without a push to
GitHub or GitLab in between.

## Point the remote at a local path instead of a URL

`remote` accepts an absolute local path exactly like it accepts a `git@`,
`ssh://`, or `https://` URL, it is still just a git transport underneath:

```nix
programs.xi.sources = {
  enable = true;
  remote = "/home/you/ghq/github.com/you/dotfiles";
  workingDir = "/home/you/ghq/github.com/you/dotfiles";
};
```

If a gitops daemon is polling this scope, it fetches from the local path on its
normal interval, same as it would from GitHub. If you are activating by hand
instead, commit and deploy:

```sh
git -C ~/ghq/github.com/you/dotfiles commit -am "wip"
xi deploy --scope user
```

No push needed, the deploy reads straight from local git history.

To skip the commit entirely and build the working tree as it stands:

```sh
xi deploy --scope user --local --force-dirty .
```

The generation that produces is marked `dirty-source`, since no commit describes
it.

Keep `remote` and `workingDir` pointing at different things if you actually want
the three-way reconciliation (`xi <scope> sources
status|diff|sync`) to mean
anything: if both name the same directory, the sources dir only ever mirrors
your own commits back at you, and the ahead/behind/diverged matrix never has an
independent remote to compare against. For pure local-iteration speed with no
reconciliation story, that collapse is harmless, you are trading it away on
purpose.

## If you are iterating on xi itself, not just your config

Override xi's own flake input for one invocation, without touching `flake.lock`:

```sh
xi deploy --override-input xi \
  "git+file:///home/you/ghq/github.com/you/xi?ref=my-branch"
```

`--override-input` takes the input name and the flake URL, and may be given more
than once. This rebuilds xi from your branch and uses it for this activation
only; your committed `flake.lock` still points wherever it normally does.

Note that an override is per-invocation. A fleet rollout drops it, since each
target resolves its own sources; `xi deploy` warns when you combine the two.

## Preview without activating

Two different things are worth previewing, and they are different commands.

To see what xi resolved, without building anything:

```sh
xi deploy --scope user -n
```

That prints the plan (scope, mechanism, destination, backend, build strategy)
and stops. It does not build, so it will not tell you what packages change.

To actually build and see the diff without activating:

```sh
xi home build
```

At system scope the equivalent is `xi os build`, `xi darwin build`, or
`xi system build`. These still need to run unprivileged and still need
`/var/lib/xi` to already exist: skipping activation does not skip the sources
lock.
