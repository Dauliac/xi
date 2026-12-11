use std::{
  env,
  path::{Path, PathBuf},
};

use clap::{Parser, Subcommand};

mod arch;
mod comp;
mod inventory;
mod man;

use comp::CompletionShell;

#[derive(Parser)]
#[command(styles = xi_core::cli_help::styles())]
struct Cli {
  #[command(subcommand)]
  command: Command,
}

#[derive(Subcommand)]
enum Command {
  /// Generate manpage
  Man {
    /// Output directory for manpage
    #[arg(long, default_value = "man")]
    out_dir: String,
  },
  /// Generate shell completions
  Completions {
    /// Output directory for completions
    #[arg(long, default_value = "comp")]
    out_dir: String,
    /// Shell to generate completions for (generates all if not specified)
    #[arg(value_enum)]
    shell:   Option<CompletionShell>,
  },
  /// Generate both manpages and completions
  Dist,
  /// Count the ad-hoc presentation left outside the UI definition, and
  /// fail on an increase over the recorded baseline
  ///
  /// Six classes: yansi styling call sites, direct print macros and
  /// non-ASCII glyph literals by source scan; color-eyre, inquire and
  /// indicatif by manifest. See `crates/xtask/src/inventory/rules.rs` for
  /// the exact counting rules and what the gate cannot see.
  Inventory {
    /// Rewrite the baseline with today's counts. The only way the
    /// baseline ever changes; a passing run never rewrites it
    #[arg(long)]
    bless: bool,
    /// Emit the live counts, the baseline and the method for each class
    /// as `xi.inventory/v1` JSON instead of the table
    #[arg(long)]
    json:  bool,
    /// Also print every counted site as `file:line`
    #[arg(long)]
    list:  bool,
  },
  /// Assert the three architecture rules: no consumer-to-renderer edge, no
  /// presentation dependency above the facade, no stream write outside the
  /// composition root
  ///
  /// Tasks 15.2 and 15.5 of `openspec/changes/xi-output-design-system`. The
  /// first two classes are checked by manifest and the third by source
  /// scan; the report states which is which, and prints what each cannot
  /// see. Known violations live in `crates/xtask/arch-allowlist.json`, each
  /// naming the bead that removes it; anything not in there fails.
  Arch {
    /// Emit the classes, the findings, the violations and the ungated
    /// counts as `xi.arch/v2` JSON instead of the table
    #[arg(long)]
    json:  bool,
    /// Ratchet the allowlist down: drop entries the tree no longer needs
    /// and lower counts that fell. Never adds one, and refuses outright
    /// while any finding is unallowed
    #[arg(long)]
    bless: bool,
  },
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let Cli { command } = Cli::parse();

  let root = project_root();
  env::set_current_dir(&root)?;

  match command {
    Command::Inventory { bless, json, list } => {
      if inventory::run(&root, bless, json, list)? {
        Ok(())
      } else {
        // Non-zero exit is the whole point: the gate fails the build on an
        // increase. The detail is already on stdout.
        std::process::exit(1);
      }
    },
    Command::Arch { json, bless } => {
      if arch::run(&root, json, bless)? {
        Ok(())
      } else {
        // Same contract as the inventory gate: a broken edge is a failed
        // build, and the detail is already on stdout.
        std::process::exit(1);
      }
    },
    Command::Man { out_dir } => {
      man::generate(&out_dir).map_err(std::convert::Into::into)
    },
    Command::Completions { out_dir, shell } => {
      comp::generate(&out_dir, shell).map_err(std::convert::Into::into)
    },
    Command::Dist => {
      let man_handle = std::thread::spawn(|| man::generate("man"));
      let comp_handle = std::thread::spawn(|| comp::generate("comp", None));

      let man_result = man_handle
        .join()
        .map_err(|_| "man thread panicked".to_string())?;
      let comp_result = comp_handle
        .join()
        .map_err(|_| "comp thread panicked".to_string())?;

      match (man_result, comp_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(e), _) | (_, Err(e)) => Err(e.into()),
      }
    },
  }
}

fn project_root() -> PathBuf {
  // Prefer walking up from the working directory: `cargo run -p xtask` from
  // a sandboxed build has no `CARGO_MANIFEST_DIR` at run time, and the one
  // baked in at compile time points at wherever the crate was built.
  if let Ok(cwd) = env::current_dir() {
    for dir in cwd.ancestors() {
      if is_workspace_root(dir) {
        return dir.to_path_buf();
      }
    }
  }

  Path::new(
    &env::var("CARGO_MANIFEST_DIR")
      .unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_owned()),
  )
  .ancestors()
  .nth(2)
  .unwrap()
  .to_path_buf()
}

/// Does `dir` hold the workspace manifest and the crates it globs?
fn is_workspace_root(dir: &Path) -> bool {
  let manifest = dir.join("Cargo.toml");
  dir.join("crates").is_dir()
    && manifest.is_file()
    && std::fs::read_to_string(&manifest)
      .is_ok_and(|text| text.contains("[workspace]"))
}
