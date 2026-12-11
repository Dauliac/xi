{
  inputs,
  ...
}:
{
  imports = [
    inputs.github-actions-nix.flakeModules.default
  ];

  perSystem =
    { config, ... }:
    {
      # Expose the generated workflows derivation as a legacyPackages entry
      # so `just workflows-sync` (or any other caller) can copy the YAML
      # into .github/workflows/ without touching other outputs.
      legacyPackages = {
        github-workflows = config.githubActions.workflowsDir;
      };

      githubActions = {
        enable = true;

        # Lint docs: PR-scoped Vale gate on prose changes. Mirrors the
        # nix-oci lint-docs workflow one-for-one so docs-only PRs still
        # get a Vale pass.
        # Fallback flake.lock refresher. Opens a single PR with the full
        # updated `flake.lock` once a week; NOT auto-merged. Mirrors
        # nix-oci's update-flake-lock workflow.
        workflows.update-flake-lock = {
          name = "Update flake.lock";

          on = {
            schedule = [ { cron = "0 3 * * 0"; } ];
            workflowDispatch = { };
          };

          permissions = {
            contents = "write";
            "pull-requests" = "write";
          };

          jobs.update = {
            runsOn = "ubuntu-latest";
            steps = [
              {
                name = "Checkout";
                uses = "actions/checkout@v4";
              }
              {
                name = "Install Nix";
                uses = "DeterminateSystems/nix-installer-action@main";
              }
              {
                name = "Update flake.lock";
                uses = "DeterminateSystems/update-flake-lock@main";
                with_ = {
                  pr-title = "chore(deps): update flake.lock";
                  pr-labels = "dependencies,nix-flake";
                  pr-body = ''
                    Automated `nix flake update` sweep. Merge only after
                    reviewing per-input changes.
                  '';
                };
              }
            ];
          };
        };

        # Deploy docs: build the mdBook site via Nix and upload to Pages.
        # Vale is a hard gate so red prose never ships.
        workflows.deploy-docs = {
          name = "Deploy Documentation";

          on = {
            push.branches = [ "main" ];
            workflowDispatch = { };
          };

          permissions = {
            contents = "read";
            pages = "write";
            id-token = "write";
          };

          concurrency = {
            group = "pages";
            cancelInProgress = false;
          };

          jobs.build = {
            runsOn = "ubuntu-latest";
            steps = [
              {
                name = "Checkout";
                uses = "actions/checkout@v4";
              }
              {
                name = "Install Nix";
                uses = "DeterminateSystems/nix-installer-action@main";
              }
              {
                name = "Cache Nix store";
                uses = "DeterminateSystems/magic-nix-cache-action@main";
              }
              {
                name = "Lint prose (Vale)";
                run = "nix build .#checks.x86_64-linux.lint-vale --print-build-logs";
              }
              {
                name = "Build documentation";
                run = "nix build .#legacyPackages.x86_64-linux.docs";
              }
              {
                name = "Upload artifact";
                uses = "actions/upload-pages-artifact@v3";
                with_ = {
                  path = "result";
                };
              }
            ];
          };

          jobs.deploy = {
            runsOn = "ubuntu-latest";
            needs = [ "build" ];
            environment = {
              name = "github-pages";
              url = "\${{ steps.deployment.outputs.page_url }}";
            };
            steps = [
              {
                id = "deployment";
                name = "Deploy to GitHub Pages";
                uses = "actions/deploy-pages@v4";
              }
            ];
          };
        };

        workflows.lint-docs = {
          name = "Lint docs";

          on = {
            pullRequest = {
              paths = [
                "**/*.md"
                ".vale.ini"
                ".vale/**"
                "nix/lint-vale.nix"
                "nix/checks.nix"
                ".github/workflows/lint-docs.yml"
              ];
            };
            push.branches = [ "main" ];
          };

          jobs.vale = {
            runsOn = "ubuntu-latest";
            steps = [
              {
                name = "Checkout";
                uses = "actions/checkout@v4";
              }
              {
                name = "Install Nix";
                uses = "DeterminateSystems/nix-installer-action@main";
              }
              {
                name = "Cache Nix store";
                uses = "DeterminateSystems/magic-nix-cache-action@main";
              }
              {
                name = "Lint prose (Vale)";
                run = "nix build .#checks.x86_64-linux.lint-vale --print-build-logs";
              }
              # docs/SUMMARY.md is authored by hand, so nothing else
              # notices when a page is added and never linked. mdBook
              # drops such a page silently, which is how
              # docs/adr/0001-three-crates-for-nix-state.md stayed out of
              # the published book while nine sites in crates/nix-facts
              # pointed at it.
              #
              # This runs here rather than relying on `nix flake check`
              # because no workflow runs `nix flake check`: build.yaml
              # runs `nix build`, check.yaml runs `just check`, test.yaml
              # runs `cargo test`. A check nothing invokes is not a gate.
              {
                name = "Check docs navigation is complete";
                run = "nix build .#checks.x86_64-linux.docs-nav --print-build-logs";
              }
            ];
          };
        };

        # The `member-roots` gate of
        # openspec/changes/nix-workspace-member-roots. It asserts that the
        # workspace members `Cargo.toml` declares are the workspace members
        # `nix/crane.nix` stages, both sides derived from the manifest.
        #
        # It gets a workflow of its own for the same reason `docs-nav` is a
        # step in `lint-docs` rather than a `nix flake check` attribute: no
        # workflow runs `nix flake check`, so an attribute in `checks` that
        # nothing invokes is not a gate. The change that introduced
        # `member-roots` landed it as exactly that - a key in the attrset,
        # reachable only by hand - which reproduced the unconsumed-producer
        # failure inside the change written to fix it.
        #
        # Why not a step beside `docs-nav`: `lint-docs` fires on `**/*.md`,
        # `.vale*` and `nix/checks.nix`. The edit `member-roots` exists to
        # catch is a new root in `Cargo.toml`'s `workspace.members` with no
        # answering edit under `nix/`, and that edit matches none of those
        # paths. A gate that cannot be triggered by the change it guards is
        # the same defect in a second costume, so the trigger is scoped to
        # the manifest, the member roots and the Nix build graph instead.
        #
        # `build.yaml` would be the other natural home - it already fires on
        # these paths - but it is hand-authored and not generated from this
        # module, and a gate split across both authoring models is a gate
        # nobody can find.
        workflows.workspace-members = {
          name = "Check workspace members";

          on = {
            pullRequest = {
              paths = [
                "Cargo.toml"
                "Cargo.lock"
                "crates/**/Cargo.toml"
                "design-system/**/Cargo.toml"
                "nix/**"
                "flake.nix"
                "flake.lock"
                ".github/workflows/workspace-members.yml"
              ];
            };
            push.branches = [ "main" ];
            workflowDispatch = { };
          };

          jobs.member-roots = {
            runsOn = "ubuntu-latest";
            steps = [
              {
                name = "Checkout";
                uses = "actions/checkout@v4";
              }
              {
                name = "Install Nix";
                uses = "DeterminateSystems/nix-installer-action@main";
              }
              {
                name = "Cache Nix store";
                uses = "DeterminateSystems/magic-nix-cache-action@main";
              }
              {
                name = "Check staged workspace members match Cargo.toml";
                run = "nix build .#checks.x86_64-linux.member-roots --print-build-logs";
              }
            ];
          };
        };
      };
    };
}
