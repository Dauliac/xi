use std::{path::PathBuf, time::Instant};

use color_eyre::{
  Result,
  eyre::{Context, bail},
};
use spam_db::{FileRecord, OptionRecord, SpamDb};
use tracing::debug;
use xi_core::sink::{Sink, Stream};
use xi_view::{Block, KeyVal, Value};

use crate::{
  render::common::print_block,
  types::{OfflineJsonOutput, OfflineOptionResult, OfflinePackageResult},
};

#[allow(clippy::cast_possible_truncation)]
pub fn run(
  limit: u64,
  json: bool,
  databases: &[PathBuf],
  query: &[String],
  sink: &Sink,
) -> Result<()> {
  let query_s = query.join(" ");
  debug!(?query_s);

  let db_paths: Vec<String> =
    databases.iter().map(|p| p.display().to_string()).collect();

  let then = Instant::now();

  let mut option_results: Vec<(String, OptionRecord)> = Vec::new();
  let mut package_results: Vec<(String, FileRecord)> = Vec::new();

  for db_path in databases {
    let db = SpamDb::open(db_path).with_context(|| {
      format!("opening SPAM database: {}", db_path.display())
    })?;

    let db_label = db_path.display().to_string();

    match db {
      SpamDb::Options(opts_db) => {
        let records = opts_db.query(&query_s).with_context(|| {
          format!("querying options database: {}", db_path.display())
        })?;
        for rec in records {
          option_results.push((db_label.clone(), rec));
        }
      },
      SpamDb::Packages(pkgs_db) => {
        let records = pkgs_db.query(&query_s).with_context(|| {
          format!("querying packages database: {}", db_path.display())
        })?;
        for rec in records {
          package_results.push((db_label.clone(), rec));
        }
      },
      SpamDb::Index(_) => {
        bail!(
          "Invalid database format for {}: expected `options` or `packages`, \
           got `index`.",
          db_path.display()
        );
      },
    }
  }

  let elapsed = then.elapsed();
  let has_results = !option_results.is_empty() || !package_results.is_empty();
  let limit = limit as usize;
  let (opt_take, pkg_take) =
    fair_split(option_results.len(), package_results.len(), limit);
  option_results.truncate(opt_take);
  package_results.truncate(pkg_take);

  if json {
    let offline_opts: Vec<OfflineOptionResult> = option_results
      .into_iter()
      .map(|(db_path, rec)| {
        OfflineOptionResult {
          db_path,
          name: rec.name,
          summary: rec.summary,
        }
      })
      .collect();

    let offline_pkgs: Vec<OfflinePackageResult> = package_results
      .into_iter()
      .map(|(db_path, rec)| {
        OfflinePackageResult {
          db_path,
          path: rec.path,
          packages: rec.packages,
        }
      })
      .collect();

    let json_output = OfflineJsonOutput {
      query: query_s,
      db_paths,
      elapsed_ms: elapsed.as_millis(),
      options: offline_opts,
      packages: offline_pkgs,
    };

    sink.line(Stream::Out, serde_json::to_string_pretty(&json_output)?);
    return Ok(());
  }

  // The preamble is about the run rather than about its answer, so it is
  // on stderr: `xi_core::sink::Stream::Err` is "everything *about* the
  // run rather than its result: progress, warnings, suggestions,
  // confirmations", where `Stream::Out` is "what a pipe downstream of
  // `xi` reads". The count of databases is already a field of the JSON
  // answer above (`db_paths`), and this line is printed after the search
  // has finished, so it is a preamble and not even live progress. The
  // separator goes with it, because every block below opens with a blank
  // of its own and one left here would only be a stray leading blank on
  // stdout. Bead xi-nrwd.6.
  sink.line(
    Stream::Err,
    format_args!("Searching {} offline database(s)...", databases.len()),
  );
  sink.line(Stream::Err, format_args!("Took {}ms", elapsed.as_millis()));
  sink.blank(Stream::Err);

  if !has_results {
    // The verdict, which is the answer the invocation was asked for and
    // happens to be empty, so it stays on stdout.
    sink.line(Stream::Out, "No results found.");
    return Ok(());
  }

  // A hit is a record about one thing: where it was found, and what is
  // known about it. It used to be a hand-formatted `  Source: ` line
  // followed by prose the consumer wrapped against a width it read
  // itself through `textwrap::Options::with_termwidth` - two of this
  // crate's four reads of the terminal from inside a consumer, which is
  // the defect the design system exists to make unrepresentable. See
  // `render::common::print_block` for the other two. The facts are rows
  // now and
  // the key column is computed by the renderer from the rows it was
  // given, so the 12-space continuation indent that used to be typed
  // under `  Packages: ` went with the wrap.
  for (db_path, rec) in &option_results {
    sink.blank(Stream::Out);
    // Monochrome since task 14.2: the name used to be blue.
    sink.line(Stream::Out, &rec.name);

    let mut fields = KeyVal::new().with("Source", Value::text(&**db_path));
    if let Some(ref summary) = rec.summary {
      fields = fields.with("Summary", Value::text(summary.replace('\n', " ")));
    }
    print_block(Block::KeyVal(fields), sink);
  }

  for (db_path, rec) in &package_results {
    sink.blank(Stream::Out);
    // Monochrome since task 14.2: the path used to be blue.
    sink.line(Stream::Out, &rec.path);

    let mut fields = KeyVal::new().with("Source", Value::text(&**db_path));
    if !rec.packages.is_empty() {
      // This read `Value::text(rec.packages.join(", "))`, with a comment
      // saying the `", "` was the one formatting decision the textwrap
      // port could not hand over: `Value` had `Text`, `Count`, `Absent`,
      // `State`, `Path` and `Origin` and no variant carrying a list for
      // a renderer to join. Bead xi-unv7 added `Value::List`, so the
      // names cross as names and what goes between them is the
      // renderer's - `LIST_RULE` in `xi-design-component`'s
      // `primitives.rs` for `Line`, and its documented twin in
      // `xi-view`'s `renderers.rs` for the `Plain` this surface draws
      // through. The separator is unchanged on purpose: the comma was
      // the right character picked in the wrong place.
      fields = fields.with("Packages", Value::list(&rec.packages));
    }
    print_block(Block::KeyVal(fields), sink);
  }

  Ok(())
}

fn fair_split(
  option_len: usize,
  package_len: usize,
  limit: usize,
) -> (usize, usize) {
  let half = limit / 2;
  let opt_take = option_len.min(half);
  let pkg_take = package_len.min(limit - opt_take);
  let opt_take =
    opt_take + (limit - opt_take - pkg_take).min(option_len - opt_take);
  (opt_take, pkg_take)
}

#[cfg(test)]
mod tests {
  use super::fair_split;

  #[test]
  fn fair_split_balances_even_budget() {
    assert_eq!(fair_split(10, 10, 6), (3, 3));
  }

  #[test]
  fn fair_split_gives_unused_package_budget_to_options() {
    assert_eq!(fair_split(10, 1, 6), (5, 1));
  }

  #[test]
  fn fair_split_gives_unused_option_budget_to_packages() {
    assert_eq!(fair_split(1, 10, 6), (1, 5));
  }

  #[test]
  fn fair_split_preserves_current_odd_limit_preference() {
    assert_eq!(fair_split(10, 10, 1), (0, 1));
  }

  #[test]
  fn fair_split_handles_zero_budget() {
    assert_eq!(fair_split(10, 10, 0), (0, 0));
  }
}
