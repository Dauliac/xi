export const meta = {
  name: "xi-e2e-review",
  description:
    "End-to-end review of a landed change against its own OpenSpec spec, with adversarial verification",
  whenToUse:
    "After an epic converges. Reviews the whole change against its spec deltas and the repo gates, not just the last diff.",
  phases: [
    {
      title: "Review",
      detail: "four independent lenses over the full change range",
    },
    {
      title: "Verify",
      detail: "skeptics try to refute each finding; majority rules",
    },
    {
      title: "Synthesize",
      detail: "rank survivors, state what was covered and clean",
    },
  ],
};

const slug = (args && args.slug) || "xi-package-verbs";
const base = (args && args.base) || "main";
const epic = (args && args.epic) || "";

const CHANGE_DIR = `openspec/changes/${slug}`;

const FINDINGS = {
  type: "object",
  properties: {
    lens: { type: "string" },
    covered: {
      type: "string",
      description: "what this lens checked that was clean",
    },
    findings: {
      type: "array",
      items: {
        type: "object",
        properties: {
          title: { type: "string" },
          file: { type: "string" },
          line: { type: "number" },
          severity: { type: "string", enum: ["critical", "major", "minor"] },
          claim: { type: "string" },
          failure: {
            type: "string",
            description: "concrete inputs or state producing the wrong result",
          },
        },
        required: ["title", "file", "claim", "failure"],
      },
    },
  },
  required: ["lens", "covered", "findings"],
};

const VERDICT = {
  type: "object",
  properties: {
    refuted: { type: "boolean" },
    why: { type: "string" },
  },
  required: ["refuted", "why"],
};

const LENSES = [
  {
    key: "spec",
    prompt:
      `Read every "#### Scenario:" block under ${CHANGE_DIR}/specs/. For each one, find the code or test that satisfies it in the diff range ${base}..HEAD. Report a finding for any scenario with nothing behind it. Use codegraph explore before grep. Cite file:line for everything.`,
  },
  {
    key: "layers",
    prompt:
      `Check the diff range ${base}..HEAD for design-system layer violations. A consumer crate must emit view models and never bytes: no byte formatting, no ink or glyph chosen at a call site, no column width picked by a caller, no priority integer reaching operator-facing output. Read design-system/semantic/src/lib.rs for the rule it enforces. Cite file:line.`,
  },
  {
    key: "gates",
    prompt:
      `Check that the diff range ${base}..HEAD does not trip this repo's existing gates. Read crates/xi-core/tests/bdd_prompt_surface.rs (exactly one manifest may declare inquire, in both TOML spellings), the bdd_manifest_discipline.rs tests (no unargued dependency, no xi-* name in a fact-store dependency table including Cargo's rename form), and the elision rule in design-system/component (no primitive takes a slice; capped sequences carry their omission). Cite file:line.`,
  },
  {
    key: "correctness",
    prompt:
      `Hunt correctness bugs in the diff range ${base}..HEAD. Concrete inputs or state that produce a wrong answer, a panic, or a silent no-op. Ignore style. Cite file:line and give the failing input for each.`,
  },
];

phase("Review");
log(`reviewing ${slug} over ${base}..HEAD with ${LENSES.length} lenses`);

const reviewed = await pipeline(
  LENSES,
  (lens) =>
    agent(lens.prompt, {
      label: `lens:${lens.key}`,
      phase: "Review",
      schema: FINDINGS,
    }),
  (review, lens) => {
    if (!review || !review.findings || review.findings.length === 0) {
      return {
        lens: lens.key,
        covered: review ? review.covered : "lens produced no result",
        confirmed: [],
      };
    }
    return parallel(
      review.findings.map((f) => () =>
        parallel([
          () =>
            agent(
              `Try to REFUTE this review finding. Default to refuted=true when uncertain. Finding: "${f.title}" at ${f.file}:${
                f.line || "?"
              }. Claim: ${f.claim}. Alleged failure: ${f.failure}. Read the actual code at that location in this repo before deciding.`,
              { label: `refute:${f.file}`, phase: "Verify", schema: VERDICT },
            ),
          () =>
            agent(
              `A second, independent attempt to REFUTE this finding, using a different angle than correctness alone: does it reproduce, does it matter, is the cited line even reachable. Default to refuted=true when uncertain. Finding: "${f.title}" at ${f.file}:${
                f.line || "?"
              }. Claim: ${f.claim}.`,
              { label: `refute2:${f.file}`, phase: "Verify", schema: VERDICT },
            ),
          () =>
            agent(
              `Third independent refutation attempt. Check whether this finding is already handled elsewhere in the repo (an existing test, an existing guard, a caller that makes it unreachable). Default to refuted=true when uncertain. Finding: "${f.title}" at ${f.file}:${
                f.line || "?"
              }. Claim: ${f.claim}.`,
              { label: `refute3:${f.file}`, phase: "Verify", schema: VERDICT },
            ),
        ]).then((votes) => {
          const live = votes.filter(Boolean);
          const kept = live.filter((v) => !v.refuted).length;
          return {
            finding: f,
            survives: live.length > 0 && kept >= 2,
            votes: live.length,
          };
        })
      ),
    ).then((judged) => ({
      lens: lens.key,
      covered: review.covered,
      confirmed: judged.filter(Boolean).filter((j) => j.survives).map((j) =>
        j.finding
      ),
      killed: judged.filter(Boolean).filter((j) => !j.survives).length,
    }));
  },
);

const results = reviewed.filter(Boolean);
const confirmed = results.flatMap((r) =>
  (r.confirmed || []).map((f) => ({ ...f, lens: r.lens }))
);
const killed = results.reduce((n, r) => n + (r.killed || 0), 0);
log(`${confirmed.length} findings survived verification, ${killed} refuted`);

phase("Synthesize");
const summary = await agent(
  `Write the review report for change ${slug}${
    epic ? ` (beads epic ${epic})` : ""
  }.

CONFIRMED FINDINGS (survived 2-of-3 adversarial refutation):
${JSON.stringify(confirmed, null, 2)}

WHAT EACH LENS COVERED AND FOUND CLEAN:
${
    JSON.stringify(
      results.map((r) => ({ lens: r.lens, covered: r.covered })),
      null,
      2,
    )
  }

${killed} further findings were refuted and are deliberately excluded.

Rank the confirmed findings worst first. State plainly what was covered and found clean, so this does not read as a review that only looked where problems were. For each confirmed finding give a one-line bd create command filing it under change:${slug}. Be concise.`,
  { label: "synthesize", phase: "Synthesize" },
);

return { slug, base, confirmed, refuted: killed, report: summary };
