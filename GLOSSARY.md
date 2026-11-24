# xi

A terminal CLI that wraps Nix. This glossary covers the terms whose meaning in
xi is narrower, or different, from their ordinary use - the ones where picking
the wrong word has already cost a wrong assumption.

## Language

### Nix state

**Fact**: A single piece of state xi learned from Nix, with the identity of the
thing it was learned about. A flake's output list is a fact; so is a store
path's size and a generation's date. _Avoid_: cache entry, cached value, record

**Fact store**: The module that owns every fact, decides when one is stale, and
is the only way to obtain one. "Store" here is the Repository sense, nothing to
do with the Nix store. _Avoid_: cache, eval cache, nix cache

**Cache**: The BINARY cache only - substituters, the push queue,
`xi cache retry`. This word is reserved and does not extend to facts, because
`crates/xi-core/
src/cache.rs` already uses it 126 times in exactly this sense
and an operator reads it in remedy text. _Avoid_: using it for anything memoised

**Nix store**: Nix's own `/nix/store`. Always say "Nix store" in full; a bare
"store" means the fact store.

**Fact consumer**: A crate that ASKS the fact store for a fact. This is the
Nix-state sense of "consumer" and NOT the output ladder's below; the two name
different sets, and the difference decides opposite dependency edges.

There is no manifest field for asking - a crate becomes one by calling
`Facts::get`, which is a source fact - so the rule the ADR states, "the fact
store may name an xi crate but must not name a consumer"
(`docs/adr/0001-three-crates-for-nix-state.md`), is written by naming the
complement: `NAMEABLE_MEMBERS = ["nix-command", "nix-facts"]` in
`crates/xi-fact-store/tests/bdd_manifest_discipline.rs`, with every other
workspace member a consumer. Taking the output ladder's definition here instead
would forbid `nix-facts`, which is the one edge the store cannot do without.
That is why the guard asserts against the named const and never against the
word: two rules may share a word, they may never share a list. _Avoid_: using
"consumer" unqualified where the fact store is in scope

### The output ladder

**Consumer**: In the OUTPUT LADDER, and only there: a crate that is none of the
facade, the composition root, a renderer or the value tier. A consumer emits a
view model and never formatted bytes.

This entry read "any crate under `crates/` that is not the facade", with
`crates/xi` as "the one exception", and that was wrong by three roles.
`Role::of` in `crates/xtask/src/arch/graph.rs` also excludes the renderers
(`xi-design-component`, `xi-design-semantic`, `xi-live`) and the value tier
(`xi-design-primitive`), and rootness is the edge rule's own scope rather than
an exception carved out of it. The gate prints the resulting set: 23 names,
measured, and `nix-command`, `nix-facts` and `xi-fact-store` are all on it. That
is correct for the edge rule this definition serves and wrong for the fact
store's, so read **Fact consumer** under "Nix state" before reusing the word.
_Avoid_: client, caller, domain crate

**Facade**: A crate whose whole job is to be the one thing consumers may name,
so that what sits behind it can change without touching them. xi has two, on
different axes: `xi-view` is the VIEW facade, the fact store is the DATA facade.
Neither axis's consumer set is the other's, which is why there are two
**Consumer** entries and not one.

**Composition root**: `crates/xi`. The single place allowed to name a renderer,
construct a `Sink`, and decide what output looks like.

**Renderer**: Something that turns a view model into bytes. `Line` draws for an
operator; `Plain` is the conformance renderer, deliberately minimal, for golden
tests and machine readers. _Avoid_: formatter, writer, printer

**View model**: The data a consumer hands to a renderer, carrying facts and no
presentation decisions. A view model that holds a delimiter has a defect.

**Ink**: A resolved colour, as the design system's semantic tier decides it.
Never a raw escape sequence and never an operator's theme colour. _Avoid_:
colour, style, SGR

**Glyph**: One character from the single declared table, chosen for a meaning
rather than an appearance.

### Where decisions live

**Tier**: One of the three design-system crates, ordered by what each may name:
`xi-design-primitive` (raw values, zero dependencies), `xi-design-semantic`
(meanings), `xi-design-component` (renderers). _Avoid_: layer, level

**Gate class**: One rule `cargo run -p xtask -- arch` enforces over the
dependency graph or the sources, which fails the build when broken.

**Allowlist entry**: A violation that exists today, named with the bead that
will remove it. Not an exemption: an exemption says a rule does not apply, and
those live in the source beside the rule.
