use std::collections::BTreeMap;

use tracing::debug;
use xi_core::{
  flake_output::{self, FlakeOutput, FlakeOutputKind},
  nix_value::{self, VersionInfo},
  sink::{Sink, Stream},
};
use xi_view::{InventoryItem, OutputKind, Renderer};

use crate::show_view;

/// A single flake output entry parsed from JSON.
struct OutputEntry {
  name:        Option<String>,
  description: Option<String>,
  output_type: Option<String>,
}

impl OutputEntry {
  fn split_name_version(&self) -> (Option<&str>, Option<VersionInfo<'_>>) {
    self
      .name
      .as_deref()
      .map_or((None, None), nix_value::parse_name_version)
  }
}

// Per-system classification, display order, and hidden categories are
// all derived from the centralised `FlakeOutput` enum and
// `flake_output::HIDDEN_CATEGORIES`.  No local constants needed.

/// Detect the kind of a top-level flake output from its JSON value.
///
/// Answers with a [`FlakeOutputKind`] rather than a word. It used to
/// return `Option<&'static str>`, and the word went into a description
/// string where no renderer could tell it from the derivation's own prose,
/// which is how the kind came to be drawn in the same ink as the sentence
/// beside it. The kind is a typed field now, and
/// `output_kind_of` is the one place it becomes something a
/// reader sees.
///
/// Three sources of evidence, in order of how much they are worth:
///
/// | evidence | answer |
/// | -------- | ------ |
/// | nix named the type | that type, through `FlakeOutputKind::from_nix_type` |
/// | nix said `unknown` or said nothing | inferred from the category name |
/// Read a flake-output category as the kind a reader is shown.
///
/// Lives in this crate, which is the only caller, because neither side can
/// hold it. `nix-flake-output` is publishable and must name no `xi-*`
/// consumer, so the method cannot sit on the taxonomy, which is where it
/// used to be as `FlakeOutputKind::into_view` importing `xi_view`.
/// `xi-view` is a facade that declares ZERO dependencies, asserted by
/// `the_facade_declares_no_dependency_at_all` in its own manifest tests,
/// so it cannot hold the mapping either. A mapping between a library and a
/// facade belongs to whoever depends on both, and that is here.
///
/// `None` is the honest answer twice. A plain derivation needs no word,
/// the name being the whole answer, and `Unknown` is the absence of a kind
/// rather than a kind of its own.
///
/// Not a `From` impl: the mapping is partial, and the orphan rule forbids
/// it here anyway, since both types are foreign to this crate.
const fn output_kind_of(kind: FlakeOutputKind) -> Option<OutputKind> {
  match kind {
    FlakeOutputKind::App => Some(OutputKind::App),
    FlakeOutputKind::NixosConfiguration | FlakeOutputKind::Configuration => {
      Some(OutputKind::Configuration)
    },
    FlakeOutputKind::Overlay => Some(OutputKind::Overlay),
    FlakeOutputKind::Module => Some(OutputKind::Module),
    FlakeOutputKind::Lib => Some(OutputKind::Lib),
    FlakeOutputKind::Template => Some(OutputKind::Template),
    FlakeOutputKind::Function => Some(OutputKind::Function),
    FlakeOutputKind::Test => Some(OutputKind::Check),
    FlakeOutputKind::Derivation | FlakeOutputKind::Unknown => None,
  }
}

/// | neither, and the category is unrecognised | `Function` |
/// | the category is per-system | `None`, handled by `render_per_system_category` |
///
/// The last inference is the one worth stating: `nix flake show` reports
/// `type: unknown` for every attribute it cannot force, and what it
/// cannot force is a function. Reporting `None` there would leave an
/// item with no kind and no prose, which reads as a broken entry rather
/// than as an opaque one.
fn detect_output_kind(
  cat_name: &str,
  value: &serde_json::Value,
) -> Option<FlakeOutputKind> {
  // Per-system categories are handled by render_per_system_category
  if FlakeOutput::is_name_per_system(cat_name) {
    return None;
  }

  let obj = value.as_object();
  let type_field = obj
    .and_then(|o| o.get("type"))
    .and_then(serde_json::Value::as_str);

  match type_field {
    // Nix told us, so there is nothing to infer.
    Some("nixpkgs-overlay") => Some(FlakeOutputKind::Overlay),
    Some("nixos-configuration") => Some(FlakeOutputKind::NixosConfiguration),
    // Nix did not say. The category name is the next best evidence, and
    // an attribute in a category this crate does not recognise is a
    // function: `nix flake show` reports `type: unknown` for anything it
    // cannot force, and the things it cannot force are functions.
    Some("unknown") | None => {
      FlakeOutputKind::infer_from_category(cat_name)
        .or(Some(FlakeOutputKind::Function))
    },
    // Every other `type` nix reports is a derivation or an app, and both
    // are decided by `from_nix_type` rather than here.
    Some(other) => Some(FlakeOutputKind::from_nix_type(other)),
  }
}

/// Returns true if a JSON object is a leaf nix flake show entry
/// (has only metadata keys like type/name/description, no real children).
fn is_leaf_output(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
  obj
    .keys()
    .all(|k| matches!(k.as_str(), "type" | "name" | "description"))
}

/// Returns true if a category value has been enriched with discovered children
/// (contains null leaf values from `nix eval` discovery).
fn is_discovered_tree(
  obj: &serde_json::Map<String, serde_json::Value>,
) -> bool {
  obj
    .values()
    .any(|v| v.is_null() || (v.is_object() && is_discovered_subtree(v)))
}

/// Check if a value looks like a discovered subtree (object without "type"
/// key).
fn is_discovered_subtree(value: &serde_json::Value) -> bool {
  value
    .as_object()
    .is_some_and(|o| !o.contains_key("type") && !o.is_empty())
}

/// Returns true if this category should be hidden by default.
fn is_hidden_category(
  cat_name: &str,
  value: &serde_json::Value,
  show_all: bool,
) -> bool {
  if show_all {
    return false;
  }

  // Explicit hide list
  if flake_output::is_hidden_by_default(cat_name) {
    return true;
  }

  // Never hide categories in the known display order
  if FlakeOutput::is_in_display_order(cat_name) {
    return false;
  }

  // Never hide categories matching known naming patterns
  if FlakeOutputKind::is_known_pattern(cat_name) {
    return false;
  }

  // Hide categories where the top-level value is a leaf type=unknown
  // (opaque functions, typically flake-parts internal attrs)
  if let Some(obj) = value.as_object()
    && is_leaf_output(obj)
  {
    return true;
  }

  false
}

/// Render the `nix flake show --json` output as an `inventory.list`.
///
/// The classification above is unchanged; what this no longer does is
/// print. It collects, hands the result to
/// [`show_view::view`](crate::show_view::view), and writes the rendered
/// bytes to the sink. That is the same shape `xi vm list` took in task
/// 2.3, and it is what lets the layout be tested without a terminal.
///
/// # `renderer`, and the test that notices if it stops being used
///
/// `renderer` is the whole surface's renderer, not a decoration on one:
/// every byte an operator reads from `xi show` comes out of the one
/// `render_to_string` below. Swapping it back for a `Plain::bare()`
/// built here compiles, changes no signature, and until bead
/// xi-nrwd.2.1.2 left the entire workspace green, because every
/// scenario in `tests/bdd_show_view.rs` builds its own `Plain` and never
/// enters this function.
///
/// `tests/bdd_show_renderer_seam.rs` is what fails now. It hands this
/// function two renderers that differ only in ink and asserts the
/// difference reaches the sink, in both directions. Reverting the
/// expression below fails two of its four scenarios. What it still
/// cannot see is which renderer the `interface.rs` arm chose, which is
/// only observable from the process bytes: bead xi-3q54.
pub fn render_flake_outputs(
  json: &serde_json::Value,
  flakeref: &str,
  show_all: bool,
  sink: &Sink,
  renderer: &dyn Renderer,
) {
  let outputs = collect_outputs(json, show_all);
  for line in renderer
    .render_to_string(&show_view::view(flakeref, &outputs))
    .lines()
  {
    sink.line(Stream::Out, line);
  }
}

/// Walk the flake's outputs into categories, counting what is withheld.
///
/// Pure: no sink, no terminal, no nix. The whole of `xi show`'s
/// classification is reachable from a test through this one function.
#[must_use]
pub fn collect_outputs(
  json: &serde_json::Value,
  show_all: bool,
) -> show_view::Outputs {
  let Some(root) = json.as_object() else {
    return show_view::Outputs {
      malformed: true,
      ..show_view::Outputs::default()
    };
  };

  let mut outputs = show_view::Outputs::default();

  // Known categories first, in display order.
  for &output in FlakeOutput::DISPLAY_ORDER {
    let cat_name = output.as_str();
    let Some(cat_value) = root.get(cat_name) else {
      continue;
    };
    collect_category(cat_name, cat_value, show_all, &mut outputs);
  }

  // Then whatever the flake declared that the order does not name.
  for (cat_name, cat_value) in root {
    if FlakeOutput::is_in_display_order(cat_name.as_str()) {
      continue;
    }
    collect_category(cat_name, cat_value, show_all, &mut outputs);
  }

  outputs
}

/// Collect one category, or count it as hidden.
fn collect_category(
  cat_name: &str,
  cat_value: &serde_json::Value,
  show_all: bool,
  outputs: &mut show_view::Outputs,
) {
  if is_hidden_category(cat_name, cat_value, show_all) {
    outputs.hidden = outputs.hidden.saturating_add(1);
    return;
  }

  let Some(cat_obj) = cat_value.as_object() else {
    outputs
      .categories
      .push(opaque_category(cat_name, cat_value));
    return;
  };

  // An empty category is dropped rather than shown with a count of
  // zero, and that is deliberate: `nix flake show` emits `packages` as
  // an object of empty per-system maps on a flake that declares none,
  // so every flake would carry a row for every category nix knows
  // about. The requirement that an empty group is stated rather than
  // dropped is about a group this surface *chose* to list; a category
  // the flake never populated is not one.
  if cat_obj.is_empty() {
    return;
  }

  if is_leaf_output(cat_obj) {
    outputs
      .categories
      .push(opaque_category(cat_name, cat_value));
    return;
  }

  if FlakeOutput::from_nix_name(cat_name) == Some(FlakeOutput::Formatter) {
    outputs.categories.push(formatter_category(cat_obj));
    return;
  }

  // lib-like outputs: a count and a pointer to `xi lib`, because the
  // attribute set is the wrong size to inline.
  if FlakeOutputKind::infer_from_category(cat_name)
    == Some(FlakeOutputKind::Lib)
  {
    let count = crate::flake_lib::count_lib_attrs(&serde_json::Value::Object(
      cat_obj.clone(),
    ));
    outputs
      .categories
      .push(show_view::Category::new(cat_name, "attrs", vec![
        InventoryItem::described(
          format!("{count} attrs"),
          "`xi lib` lists them",
        ),
      ]));
    return;
  }

  if FlakeOutput::is_name_per_system(cat_name) {
    // A per-system category where no system has any attribute is a
    // category nix emitted and the flake never filled in.
    let has_any_attr = cat_obj.values().any(|system_value| {
      system_value
        .as_object()
        .is_some_and(|attrs| !attrs.is_empty())
    });
    if !has_any_attr {
      return;
    }
    outputs.categories.push(show_view::Category::new(
      cat_name,
      noun_for(cat_name),
      per_system_members(cat_obj, cat_name),
    ));
  } else if is_discovered_tree(cat_obj) {
    if let Some(count) = count_tests_only(cat_obj) {
      outputs.categories.push(show_view::Category::new(
        cat_name,
        "tests",
        vec![InventoryItem::bare(format!("{count} tests"))],
      ));
    } else {
      outputs.categories.push(show_view::Category::new(
        cat_name,
        noun_for(cat_name),
        discovered_members(cat_obj, cat_name, ""),
      ));
    }
  } else {
    outputs.categories.push(show_view::Category::new(
      cat_name,
      noun_for(cat_name),
      flat_members(cat_obj, cat_name),
    ));
  }
}

/// What a category's members are called, as a plural noun.
///
/// `InventoryGroup` renders `{name} ({count} {noun})` and does not
/// pluralise, so the noun has to arrive plural or every category with
/// more than one member reads `packages (3 derivation)`.
///
/// A trailing `s` is correct for all eleven of `FlakeOutputKind`'s
/// labels: derivation, app, nixos-configuration, overlay, module,
/// configuration, lib, template, function, test, unknown. None of them
/// is irregular, so the rule is a rule rather than a guess, and a
/// twelfth that was would show up here rather than on the page.
///
/// A category whose kind cannot be inferred reads `3 outputs`. Using
/// the category's own name would print it twice, because the name is
/// already the group's.
///
/// The plural is wrong for a count of exactly one: `packages (1
/// derivations)`. That is the component's, not this caller's.
/// `InventoryGroup` holds one noun and the renderer writes `{count}
/// {noun}` without pluralising, so a noun can only be right for one of
/// the two cases, and the shipped `xi vm list` carries the same wart
/// (`vms (1 VMs)`) with none of its tests exercising a count of one.
/// Plural is the choice that is right more often and the one already
/// shipping, so it is the one taken here rather than a second
/// convention. Tracked as bead xi-8bat.
fn noun_for(cat_name: &str) -> String {
  FlakeOutputKind::infer_from_category(cat_name).map_or_else(
    || "outputs".to_owned(),
    |kind| format!("{}s", kind.as_str()),
  )
}

/// A top-level output that is an opaque value (`type=unknown`).
fn opaque_category(
  cat_name: &str,
  value: &serde_json::Value,
) -> show_view::Category {
  let kind = value
    .as_object()
    .and_then(|o| o.get("type"))
    .and_then(serde_json::Value::as_str)
    .unwrap_or("unknown");

  let label = match kind {
    "unknown" => {
      FlakeOutputKind::infer_from_category(cat_name)
        .map_or("opaque", FlakeOutputKind::as_str)
    },
    other => other,
  };

  show_view::Category::new(cat_name, label, vec![InventoryItem::bare(label)])
}

/// The formatter category, which is one name per system rather than a
/// set of attributes.
fn formatter_category(
  cat_obj: &serde_json::Map<String, serde_json::Value>,
) -> show_view::Category {
  let name = cat_obj.values().find_map(|system_value| {
    let entry = parse_entry(system_value);
    let (pkg_name, _) = entry.split_name_version();
    pkg_name.map(ToOwned::to_owned)
  });

  let members = name.map_or_else(Vec::new, |n| vec![InventoryItem::bare(n)]);
  show_view::Category::new("formatter", "formatter", members)
}

/// Returns true if a discovered tree node looks like a test result
/// (e.g. from `lib.runTests` or `nix-unit`: `{ expected = ...; expr = ...; }`).
fn is_test_result_node(
  obj: &serde_json::Map<String, serde_json::Value>,
) -> bool {
  obj.contains_key("expected") && obj.contains_key("expr")
}

/// Count the total number of test leaves in a discovered tree.
/// Returns `Some(count)` if ALL leaves are test results, `None` otherwise.
fn count_tests_only(
  obj: &serde_json::Map<String, serde_json::Value>,
) -> Option<usize> {
  let mut count = 0;
  for value in obj.values() {
    if value.is_null() {
      // Non-test leaf found → not a pure test tree
      return None;
    } else if let Some(child_obj) = value.as_object() {
      if is_test_result_node(child_obj) {
        count += 1;
      } else {
        // Nested group — recurse
        count += count_tests_only(child_obj)?;
      }
    }
  }
  Some(count)
}

/// Flatten a discovered attribute tree into inventory members.
///
/// Discovered trees come from `nix eval` enrichment, where leaf values
/// are `null` and nested containers are objects without `type` keys.
///
/// The nesting is flattened into a dotted name rather than indented,
/// because an `InventoryGroup` is a flat set of members and a tree
/// drawn with leading spaces inside one would be a second layout
/// competing with the component's own. `checks.unit.parses` carries
/// exactly what two levels of indentation carried, and it is also what
/// the operator would type.
fn discovered_members(
  obj: &serde_json::Map<String, serde_json::Value>,
  cat_name: &str,
  prefix: &str,
) -> Vec<InventoryItem> {
  let mut out = Vec::new();
  for (name, value) in obj {
    let qualified = if prefix.is_empty() {
      name.clone()
    } else {
      format!("{prefix}.{name}")
    };

    if value.is_null() {
      out.push(leaf_item(
        &qualified,
        name,
        FlakeOutputKind::infer_from_category(cat_name),
      ));
    } else if let Some(child) = value.as_object() {
      if is_test_result_node(child) {
        out.push(leaf_item(&qualified, name, Some(FlakeOutputKind::Test)));
      } else {
        out.extend(discovered_members(child, cat_name, &qualified));
      }
    }
  }
  out
}

/// One leaf of a discovered tree, with its kind and its flags.
///
/// The third builder in this file to carry the same defect, and the one
/// the architecture gate could still see after the other two were ported:
/// it wrote the literal `[default]` into a description string, which the
/// `formatting-outside-layers` class counts as a delimiter chosen at a
/// call site. It was right to.
///
/// A leaf is `default` when that is what it is called. That is this
/// function's own rule rather than the caller's, because a discovered tree
/// has no sibling count to compare against - unlike the two deduplicating
/// builders, which only mark a default when there is something else for it
/// to be the default of.
fn leaf_item(
  qualified: &str,
  name: &str,
  kind: Option<FlakeOutputKind>,
) -> InventoryItem {
  let mut item = InventoryItem::bare(qualified);
  if let Some(of) = kind.and_then(output_kind_of) {
    item = item.of_kind(of);
  }
  if name == "default" {
    item = item.defaulted();
  }
  item
}

/// The members of a per-system category, with `default` aliases
/// deduplicated.
fn per_system_members(
  cat_obj: &serde_json::Map<String, serde_json::Value>,
  cat_name: &str,
) -> Vec<InventoryItem> {
  let mut attrs: BTreeMap<String, OutputEntry> = BTreeMap::new();

  for system_value in cat_obj.values() {
    if FlakeOutput::from_nix_name(cat_name) == Some(FlakeOutput::Formatter) {
      let entry = parse_entry(system_value);
      if entry.name.is_some()
        && attrs.get("default").is_none_or(|e| e.name.is_none())
      {
        attrs.insert("default".to_string(), entry);
      } else {
        attrs
          .entry("default".to_string())
          .or_insert_with(empty_entry);
      }
      continue;
    }

    let Some(attrs_obj) = system_value.as_object() else {
      continue;
    };

    for (attr_name, attr_value) in attrs_obj {
      let entry = parse_entry(attr_value);
      if entry.name.is_some()
        && attrs.get(attr_name).is_none_or(|e| e.name.is_none())
      {
        attrs.insert(attr_name.clone(), entry);
      } else {
        attrs.entry(attr_name.clone()).or_insert_with(empty_entry);
      }
    }
  }

  let default_alias_target = attrs.get("default").and_then(|default_entry| {
    let default_name = default_entry.name.as_deref()?;
    attrs
      .iter()
      .find(|(k, e)| {
        k.as_str() != "default" && e.name.as_deref() == Some(default_name)
      })
      .map(|(k, _)| k.clone())
  });

  // Once "default" is deduped away (as a bare entry or as an alias), a
  // single remaining entry has nothing to be "default" relative to.
  let effective_len = attrs.len() - usize::from(default_alias_target.is_some());

  let mut out = Vec::new();
  for (attr_name, entry) in &attrs {
    if attr_name == "default" && default_alias_target.is_some() {
      continue;
    }

    let is_default = effective_len > 1
      && (attr_name == "default"
        || default_alias_target
          .as_deref()
          .is_some_and(|target| target == attr_name));

    out.push(entry_item(attr_name, entry, is_default));
  }
  out
}

/// The members of a flat category, with `default` aliases deduplicated.
fn flat_members(
  cat_obj: &serde_json::Map<String, serde_json::Value>,
  cat_name: &str,
) -> Vec<InventoryItem> {
  let default_alias_target = cat_obj.get("default").and_then(|default_value| {
    cat_obj
      .iter()
      .find(|(k, v)| k.as_str() != "default" && *v == default_value)
      .map(|(k, _)| k.clone())
  });

  let effective_len =
    cat_obj.len() - usize::from(default_alias_target.is_some());

  let mut out = Vec::new();
  for (name, value) in cat_obj {
    if name == "default" && default_alias_target.is_some() {
      continue;
    }

    let is_default = effective_len > 1
      && (name == "default"
        || default_alias_target
          .as_deref()
          .is_some_and(|target| target == name));

    let entry = parse_entry(value);
    let kind = detect_output_kind(cat_name, value);

    let mut item = InventoryItem::bare(name.clone());
    if is_default {
      item = item.defaulted();
    }
    // What nix said it is, falling back to what the category implies.
    // Both arrive as a `FlakeOutputKind` and resolve through the one
    // mapping, so a kind reaches the renderer as a kind rather than as
    // a word joined into prose.
    if let Some(of) = entry
      .output_type
      .as_deref()
      .map(FlakeOutputKind::from_nix_type)
      .or(kind)
      .and_then(output_kind_of)
    {
      item = item.of_kind(of);
    }
    if let Some(ref d) = entry.description {
      item.description = Some(d.clone());
    }
    out.push(item);
  }
  out
}

/// One derivation entry, as an inventory member.
///
/// Each fact goes in its own field. This used to build one string -
/// `xi_core::nix_value::render_entry` for the name, the version and the
/// `[default]`/`[dirty]` tags, then `push_word` for the package name and
/// the description - and by the time a renderer saw it there was no way
/// to tell a flag from a word. See [`InventoryItem`] for the whole
/// argument.
///
/// The `pkg_name` row is the one that stays prose, and deliberately: it
/// is only ever written when the derivation's own name differs from the
/// attribute it is reached by, which is a remark about the entry rather
/// than a property of it.
fn entry_item(
  attr_name: &str,
  entry: &OutputEntry,
  is_default: bool,
) -> InventoryItem {
  let (pkg_name, version_info) = entry.split_name_version();

  let mut item = InventoryItem::bare(attr_name);
  if let Some(info) = version_info.as_ref() {
    item = item.at_version(info.version);
    if info.dirty {
      item = item.from_dirty_tree();
    }
  }
  if is_default {
    item = item.defaulted();
  }

  // Prose, in the order a reader meets it: what the derivation calls
  // itself when that is not what we asked for, then what it says it is.
  let mut description = String::new();
  if version_info.is_none()
    && let Some(n) = pkg_name
    && n != attr_name
  {
    description.push_str(n);
  }
  if let Some(ref d) = entry.description {
    push_word(&mut description, d);
  }
  if !description.is_empty() {
    item.description = Some(description);
  }
  item
}

/// Append `word` to `text`, with a single space when `text` already has
/// something in it.
///
/// One function, because "an absent description is not a dangling
/// separator" is the same defect pointed at the join: a caller that
/// appended ` - {d}` unconditionally is how `nix-lib-docs - ` reached
/// the screen. There is nothing here that can emit a separator with
/// nothing after it, because the separator is only written when there
/// is already something before it and `word` is only ever a value that
/// exists.
fn push_word(text: &mut String, word: &str) {
  if !text.is_empty() {
    text.push(' ');
  }
  text.push_str(word);
}

fn parse_entry(value: &serde_json::Value) -> OutputEntry {
  let obj = value.as_object();
  OutputEntry {
    name:        obj
      .and_then(|o| o.get("name"))
      .and_then(serde_json::Value::as_str)
      .map(String::from),
    // A blank description is an *absent* one. `nix flake show` reports
    // `"description": ""` for an output whose meta has none, and
    // `Some("")` passes the `if let Some(d)` guard at every print site,
    // which is how `xi show` printed `nix-lib-docs - ` with nothing
    // after the separator. "An absent description is not a dangling
    // separator": the emptiness is recognised once, here, rather than
    // guarded against at each of the two printers.
    description: obj
      .and_then(|o| o.get("description"))
      .and_then(serde_json::Value::as_str)
      .map(str::trim)
      .filter(|d| !d.is_empty())
      .map(String::from),
    output_type: obj
      .and_then(|o| o.get("type"))
      .and_then(serde_json::Value::as_str)
      .map(String::from),
  }
}

const fn empty_entry() -> OutputEntry {
  OutputEntry {
    name:        None,
    description: None,
    output_type: None,
  }
}

/// Nix expression to recursively discover attribute names up to depth 4.
///
/// Returns `null` for leaf values (functions, derivations, evaluated module
/// sets, and module definitions with `imports`). Returns nested objects for
/// namespace containers.
pub const DISCOVER_ATTRS_NIX: &str =
  "x: let go = d: v: if d == 0 then null else if !(builtins.isAttrs v) then \
   null else let names = builtins.attrNames v; in if builtins.elem \"config\" \
   names && builtins.elem \"options\" names then null else if builtins.elem \
   \"imports\" names then null else if builtins.elem \"outPath\" names || \
   builtins.elem \"drvPath\" names then null else if builtins.elem \
   \"expected\" names && builtins.elem \"expr\" names then null else \
   builtins.mapAttrs (_: go (d - 1)) v; in go 4 x";

/// Nix expression applied to `packages.<system>` to pull a per-package
/// `meta`/`pname`/`version` subset for `xi doctor`'s metadata check group
/// (`discover_package_meta` in `lib.rs`).
///
/// Deliberately reads *only* `meta`, `pname`, and `version` - all plain Nix
/// attributes available on a derivation at eval time without building
/// anything. It MUST NOT be changed to use `builtins.readDir`,
/// `builtins.pathExists` on a derivation output, or any other mechanism
/// that reads a package's *built* output: that would be
/// import-from-derivation and would silently force a full build of every
/// package just to run `xi doctor`, defeating the point of a fast health
/// check.
pub const PACKAGE_META_NIX: &str =
  "pkgs: builtins.mapAttrs (name: pkg: let meta = pkg.meta or {}; in { \
   hasDescription = (meta.description or null) != null; hasLicense = \
   (meta.license or null) != null; maintainersCount = builtins.length \
   (meta.maintainers or []); hasPlatforms = (meta.platforms or null) != null; \
   version = pkg.version or null; pname = pkg.pname or null; mainProgram = \
   meta.mainProgram or null; insecure = meta.insecure or false; \
   knownVulnerabilitiesCount = builtins.length (meta.knownVulnerabilities or \
   []); }) pkgs";

/// Enrich a flake JSON by discovering children of leaf categories.
///
/// For each top-level category that is a leaf (e.g. `{"type": "unknown"}`),
/// this replaces it with the discovered tree from `nix eval`.
pub fn enrich_flake_json(
  json: &mut serde_json::Value,
  discovered: &[(String, serde_json::Value)],
) {
  let Some(root) = json.as_object_mut() else {
    return;
  };

  for (cat_name, tree) in discovered {
    // Only enrich if current value is a leaf
    if let Some(current) = root.get(cat_name)
      && let Some(obj) = current.as_object()
      && is_leaf_output(obj)
      && !tree.is_null()
    {
      debug!(cat_name, "Enriching leaf category with discovered tree");
      root.insert(cat_name.clone(), tree.clone());
    }
  }
}

/// Return the list of leaf category names that should be discovered.
///
/// Pure: it reads the parsed JSON and allocates a list. Discarding the
/// list discards the whole call, which is why it is `must_use`.
#[must_use]
pub fn leaf_categories_to_discover(json: &serde_json::Value) -> Vec<String> {
  let Some(root) = json.as_object() else {
    return Vec::new();
  };

  root
    .iter()
    .filter_map(|(name, value)| {
      // Skip hidden-by-default categories
      if flake_output::is_hidden_by_default(name.as_str()) {
        return None;
      }

      // Only discover leaf outputs
      let obj = value.as_object()?;
      if is_leaf_output(obj) {
        Some(name.clone())
      } else {
        None
      }
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Scenario: An absent description is not a dangling separator.
  ///
  /// `xi show` printed `nix-lib-docs - ` with nothing after the
  /// separator, because `nix flake show` reports `"description": ""`
  /// for an output whose meta has none and `Some("")` satisfies the
  /// `if let Some(d)` guard at both print sites. Recognising the
  /// emptiness during parsing is what makes the two printers correct
  /// without either of them knowing about it.
  #[test]
  fn an_absent_description_is_not_a_dangling_separator() {
    for blank in ["", "   ", "\t", "\n"] {
      let value = serde_json::json!({ "description": blank });
      assert_eq!(
        parse_entry(&value).description,
        None,
        "a blank description is an absent one, got {blank:?}"
      );
    }

    // A real description survives, and keeps its own inner spacing.
    let value = serde_json::json!({ "description": "  a real one  " });
    assert_eq!(
      parse_entry(&value).description.as_deref(),
      Some("a real one")
    );

    // A missing key is still absent, which was already true.
    assert_eq!(parse_entry(&serde_json::json!({})).description, None);
  }

  // Name/version parsing itself is tested in `xi_core::nix_value`; these
  // tests cover the `OutputEntry`-specific wiring (missing `name` field).
  #[test]
  fn no_name() {
    let e = empty_entry();
    let (pkg, vi) = e.split_name_version();
    assert!(pkg.is_none());
    assert!(vi.is_none());
  }

  #[test]
  fn hidden_debug_output() {
    let val = serde_json::json!({"type": "unknown"});
    assert!(is_hidden_category("debug", &val, false));
    assert!(!is_hidden_category("debug", &val, true));
  }

  #[test]
  fn hidden_all_systems() {
    let val = serde_json::json!({"type": "unknown"});
    assert!(is_hidden_category("allSystems", &val, false));
  }

  #[test]
  fn visible_known_category_in_order() {
    // Categories in CATEGORY_ORDER should never be hidden
    let val = serde_json::json!({"type": "unknown"});
    assert!(!is_hidden_category("homeConfigurations", &val, false));
    assert!(!is_hidden_category("homeModules", &val, false));
    assert!(!is_hidden_category("darwinConfigurations", &val, false));
    assert!(!is_hidden_category("overlays", &val, false));
  }

  #[test]
  fn visible_known_pattern() {
    // Categories matching naming patterns should not be hidden
    let val = serde_json::json!({"type": "unknown"});
    assert!(!is_hidden_category("systemConfigs", &val, false));
    assert!(!is_hidden_category("customModules", &val, false));
    assert!(!is_hidden_category("myConfigurations", &val, false));
  }

  #[test]
  fn hidden_unknown_opaque() {
    // Unknown categories with type=unknown (no known pattern) should be hidden
    let val = serde_json::json!({"type": "unknown"});
    assert!(is_hidden_category("someInternalThing", &val, false));
  }

  #[test]
  fn visible_known_category() {
    let val = serde_json::json!({"default": {"type": "nixpkgs-overlay"}});
    assert!(!is_hidden_category("overlays", &val, false));
  }

  #[test]
  fn detect_module_from_name() {
    let val = serde_json::json!({"type": "unknown"});
    assert_eq!(
      detect_output_kind("homeModules", &val),
      Some(FlakeOutputKind::Module)
    );
    assert_eq!(
      detect_output_kind("nixosModules", &val),
      Some(FlakeOutputKind::Module)
    );
  }

  #[test]
  fn detect_config_from_name() {
    let val = serde_json::json!({"type": "unknown"});
    assert_eq!(
      detect_output_kind("homeConfigurations", &val),
      Some(FlakeOutputKind::Configuration)
    );
  }

  #[test]
  fn leaf_output_detection() {
    let leaf: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({"type": "unknown"}))
        .expect("valid json");
    assert!(is_leaf_output(&leaf));

    let container: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "gary": {"type": "nixos-configuration"},
        "spongebob": {"type": "nixos-configuration"}
      }))
      .expect("valid json");
    assert!(!is_leaf_output(&container));
  }

  #[test]
  fn discovered_tree_detection() {
    let discovered: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "dauliac": null,
        "juliendauliac": null
      }))
      .expect("valid json");
    assert!(is_discovered_tree(&discovered));

    let nested: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "generic": {"mod1": null, "mod2": null},
        "nixos": {"mod3": null}
      }))
      .expect("valid json");
    assert!(is_discovered_tree(&nested));

    let regular: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "gary": {"type": "nixos-configuration"}
      }))
      .expect("valid json");
    assert!(!is_discovered_tree(&regular));
  }

  #[test]
  fn enrich_replaces_leaf() {
    let mut json = serde_json::json!({
      "homeConfigurations": {"type": "unknown"},
      "nixosConfigurations": {
        "gary": {"type": "nixos-configuration"}
      }
    });

    let discovered = vec![(
      "homeConfigurations".to_string(),
      serde_json::json!({"dauliac": null, "juliendauliac": null}),
    )];

    enrich_flake_json(&mut json, &discovered);

    assert_eq!(
      json["homeConfigurations"],
      serde_json::json!({"dauliac": null, "juliendauliac": null})
    );
    // nixosConfigurations should be unchanged
    assert_eq!(
      json["nixosConfigurations"]["gary"]["type"],
      "nixos-configuration"
    );
  }

  #[test]
  fn enrich_skips_non_leaf() {
    let mut json = serde_json::json!({
      "nixosConfigurations": {
        "gary": {"type": "nixos-configuration"}
      }
    });

    let discovered = vec![(
      "nixosConfigurations".to_string(),
      serde_json::json!({"gary": null}),
    )];

    enrich_flake_json(&mut json, &discovered);

    // Should NOT be replaced since it's not a leaf
    assert_eq!(
      json["nixosConfigurations"]["gary"]["type"],
      "nixos-configuration"
    );
  }

  #[test]
  fn leaf_categories_found() {
    let json = serde_json::json!({
      "homeConfigurations": {"type": "unknown"},
      "nixosConfigurations": {
        "gary": {"type": "nixos-configuration"}
      },
      "modules": {"type": "unknown"},
      "debug": {"type": "unknown"}
    });

    let leaves = leaf_categories_to_discover(&json);
    assert!(leaves.contains(&"homeConfigurations".to_string()));
    assert!(leaves.contains(&"modules".to_string()));
    assert!(!leaves.contains(&"nixosConfigurations".to_string()));
    // debug is in HIDDEN_BY_DEFAULT, so skip it
    assert!(!leaves.contains(&"debug".to_string()));
  }

  #[test]
  fn flat_category_default_alias_detected() {
    let cat_obj: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "default": {"type": "nixpkgs-overlay"},
        "myOverlay": {"type": "nixpkgs-overlay"}
      }))
      .expect("valid json map");

    let default_alias_target =
      cat_obj.get("default").and_then(|default_value| {
        cat_obj
          .iter()
          .find(|(k, v)| k.as_str() != "default" && *v == default_value)
          .map(|(k, _)| k.clone())
      });

    assert_eq!(default_alias_target.as_deref(), Some("myOverlay"));
  }

  #[test]
  fn flat_category_default_no_alias_when_unique() {
    let cat_obj: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "default": {"type": "nixpkgs-overlay"},
        "other": {"type": "unknown"}
      }))
      .expect("valid json map");

    let default_alias_target =
      cat_obj.get("default").and_then(|default_value| {
        cat_obj
          .iter()
          .find(|(k, v)| k.as_str() != "default" && *v == default_value)
          .map(|(k, _)| k.clone())
      });

    assert!(default_alias_target.is_none());
  }

  #[test]
  fn flat_category_default_no_alias_when_only_default() {
    let cat_obj: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "default": {"type": "unknown"}
      }))
      .expect("valid json map");

    let default_alias_target =
      cat_obj.get("default").and_then(|default_value| {
        cat_obj
          .iter()
          .find(|(k, v)| k.as_str() != "default" && *v == default_value)
          .map(|(k, _)| k.clone())
      });

    assert!(default_alias_target.is_none());
  }

  #[test]
  fn infer_module_kind() {
    assert_eq!(
      FlakeOutputKind::infer_from_category("modules"),
      Some(FlakeOutputKind::Module)
    );
    assert_eq!(
      FlakeOutputKind::infer_from_category("nixosModules"),
      Some(FlakeOutputKind::Module)
    );
    assert_eq!(
      FlakeOutputKind::infer_from_category("homeModules"),
      Some(FlakeOutputKind::Module)
    );
  }

  #[test]
  fn infer_config_kind() {
    assert_eq!(
      FlakeOutputKind::infer_from_category("homeConfigurations"),
      Some(FlakeOutputKind::Configuration)
    );
    assert_eq!(
      FlakeOutputKind::infer_from_category("systemConfigs"),
      Some(FlakeOutputKind::Configuration)
    );
  }

  #[test]
  fn infer_lib_kind() {
    assert_eq!(
      FlakeOutputKind::infer_from_category("lib"),
      Some(FlakeOutputKind::Lib)
    );
    assert_eq!(
      FlakeOutputKind::infer_from_category("evalLib"),
      Some(FlakeOutputKind::Lib)
    );
    assert_eq!(
      FlakeOutputKind::infer_from_category("myLibs"),
      Some(FlakeOutputKind::Lib)
    );
  }

  #[test]
  fn infer_no_kind_for_unknown() {
    // "templates" and "packages" are known FlakeOutput variants,
    // so they DO have inferred kinds now. Test truly unknown names instead.
    assert_eq!(FlakeOutputKind::infer_from_category("randomThing"), None);
    assert_eq!(FlakeOutputKind::infer_from_category("myStuff"), None);
  }

  #[test]
  fn test_result_node_detected() {
    let node: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "expected": {"container1": {"cve": null}},
        "expr": {"container1": {"cve": null}}
      }))
      .expect("valid json");
    assert!(is_test_result_node(&node));
  }

  #[test]
  fn test_result_node_scalar() {
    let node: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "expected": null,
        "expr": null
      }))
      .expect("valid json");
    assert!(is_test_result_node(&node));
  }

  #[test]
  fn test_result_node_not_detected_without_both_keys() {
    let node: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "expected": null,
        "something_else": null
      }))
      .expect("valid json");
    assert!(!is_test_result_node(&node));
  }

  #[test]
  fn test_result_node_not_detected_for_regular() {
    let node: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "mod1": null,
        "mod2": null
      }))
      .expect("valid json");
    assert!(!is_test_result_node(&node));
  }

  #[test]
  fn count_tests_all_tests() {
    let tree: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "test1": {"expected": null, "expr": null},
        "test2": {"expected": "foo", "expr": "foo"}
      }))
      .expect("valid json");
    assert_eq!(count_tests_only(&tree), Some(2));
  }

  #[test]
  fn count_tests_mixed_tree() {
    let tree: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "test1": {"expected": null, "expr": null},
        "lib_func": null
      }))
      .expect("valid json");
    assert_eq!(count_tests_only(&tree), None);
  }

  #[test]
  fn count_tests_nested() {
    let tree: serde_json::Map<String, serde_json::Value> =
      serde_json::from_value(serde_json::json!({
        "group1": {
          "test1": {"expected": null, "expr": null},
          "test2": {"expected": null, "expr": null}
        },
        "test3": {"expected": null, "expr": null}
      }))
      .expect("valid json");
    assert_eq!(count_tests_only(&tree), Some(3));
  }

  #[test]
  fn discover_nix_expr_detects_tests() {
    // The DISCOVER_ATTRS_NIX expression should contain the
    // expected+expr leaf detection
    assert!(
      DISCOVER_ATTRS_NIX.contains("\"expected\""),
      "DISCOVER_ATTRS_NIX should detect expected+expr test nodes"
    );
    assert!(
      DISCOVER_ATTRS_NIX.contains("\"expr\""),
      "DISCOVER_ATTRS_NIX should detect expected+expr test nodes"
    );
  }
}
