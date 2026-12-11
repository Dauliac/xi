export const meta = {
  name: "xi-implem-wave",
  description:
    "Implement one wave of an OpenSpec-derived bead DAG: shared foundations first, then the independent sections in parallel worktrees, each verified against its spec scenarios",
  whenToUse:
    "When a bead DAG exists, 2 to 4 sections are genuinely independent, and the operator has asked for orchestration. For 1 section run it directly; for 5+ write-heavy sections use herdr tabs via the implem skill.",
  phases: [
    {
      title: "Foundation",
      detail: "the section that changes shared facade types, alone",
    },
    { title: "Sections", detail: "independent sections, one worktree each" },
    {
      title: "Verify",
      detail: "adversarial check of each section against its spec scenarios",
    },
    { title: "Report", detail: "what landed, what is open, what to do next" },
  ],
};

// The Workflow tool hands `args` through verbatim. A caller that passes a
// JSON-encoded string instead of an object silently yields undefined for every
// field, which once produced a wave that reported success having run nothing
// (run wf_315c1bd5-6be). Coerce, then refuse to proceed with no work.
const input = typeof args === "string" ? JSON.parse(args) : (args || {});

const slug = input.slug || "xi-package-verbs";
const epic = input.epic || "";
const foundation = input.foundation || null;
const sections = input.sections || [];
const workdir = input.workdir || "the current checkout";

if (!foundation && sections.length === 0) {
  throw new Error(
    "xi-implem-wave: no foundation and no sections. Pass args as a JSON object, " +
      "not a JSON-encoded string. A wave with no work must fail loudly, because " +
      "an empty report is indistinguishable from a wave that never started.",
  );
}

const CHANGE_DIR = `openspec/changes/${slug}`;

const OUTCOME = {
  type: "object",
  properties: {
    section: { type: "string" },
    beadsClosed: { type: "array", items: { type: "string" } },
    beadsLeftOpen: { type: "array", items: { type: "string" } },
    commits: { type: "array", items: { type: "string" } },
    gates: {
      type: "string",
      description: "exactly which gates ran and their result",
    },
    blockers: {
      type: "string",
      description: "what stopped you, empty if nothing did",
    },
    worktree: { type: "string" },
  },
  required: ["section", "beadsClosed", "beadsLeftOpen", "gates", "blockers"],
};

const VERIFY = {
  type: "object",
  properties: {
    section: { type: "string" },
    scenariosSatisfied: { type: "number" },
    scenariosUnsatisfied: { type: "array", items: { type: "string" } },
    gatesTripped: { type: "array", items: { type: "string" } },
    overclaimed: {
      type: "array",
      items: { type: "string" },
      description: "beads closed whose work is not actually present",
    },
  },
  required: [
    "section",
    "scenariosSatisfied",
    "scenariosUnsatisfied",
    "gatesTripped",
    "overclaimed",
  ],
};

function brief(section, where) {
  return `You are implementing section ${section.id} ("${section.title}") of the OpenSpec change ${slug}, in ${where}.

READ FIRST, in this order:
  1. ${CHANGE_DIR}/proposal.md  - the Why and the Non-Goals. The non-goals bind you.
  2. ${CHANGE_DIR}/design.md    - the seam, the gates, and what was already withdrawn.
  3. ${CHANGE_DIR}/specs/       - the scenarios your work must satisfy.
  4. ${CHANGE_DIR}/tasks.md     - section ${section.id} is yours. Other sections are not.

BEADS: your work is tracked under label change:${slug}${
    epic ? `, epic ${epic}` : ""
  }.
  bd ready --labels "change:${slug}"   then claim only beads whose id starts with ${section.beadPrefix}
  For each: bd update <id> --claim, implement, bd note <id> "<why, not what>", bd close <id>.
  A bead whose work fails stays OPEN with the failure in a bd note. Never close a bead you did not finish, and never auto-retry.

CODE INTELLIGENCE: run \`codegraph index\` once before reading anything (a fresh worktree has no index), then prefer \`codegraph explore "<symbols>"\` over grep.

GATES, before every commit, stopping at the first failure:
    just fix     (scope the formatter to your own paths if the tree carries unrelated work)
    just check
    just test
  Redirect test output to a file and check the exit code on its own line. Never pipe through tail: it truncates the summary and masks the exit status.

COMMITS: one bead, one commit, written as the bead closes rather than saved up. Conventional prefix. Body carries Why / What changed / Evidence / Verification, and a Refs: line with bd:<id> and openspec:${slug}. Claim no evidence you did not produce. Do not push and do not open a PR.

HARD CONSTRAINTS from the design, which the gates enforce and which you must not work around:
  - No production code path writes a .nix file. Every .nix write under crates/ is a test fixture and stays that way.
  - No consumer crate formats bytes, chooses an ink or glyph, or picks a column width. Name a token instead.
  - No operator-facing output contains a Nix priority integer. The word is "shadow".
  - Exactly one manifest in the workspace may declare inquire.
  - A capped sequence carries its own omission; no primitive takes a bare slice.

SCOPE: touch only what section ${section.id} needs. If you find a defect outside it, file a bead and leave it.

If the spec and the code genuinely disagree, stop and report it as a blocker rather than guessing: that is a design-phase decision, not yours.

Return the structured outcome. Be honest about beads you left open.`;
}

if (foundation) {
  phase("Foundation");
  log(
    `foundation section ${foundation.id} runs alone: it changes shared facade types`,
  );
  const found = await agent(
    brief(foundation, `the git worktree at ${workdir}`),
    {
      label: `impl:${foundation.id}`,
      phase: "Foundation",
      schema: OUTCOME,
    },
  );
  log(
    found
      ? `foundation: ${found.beadsClosed.length} closed, ${found.beadsLeftOpen.length} open, gates: ${found.gates}`
      : "foundation produced no result",
  );
  if (found && found.blockers) log(`foundation blocker: ${found.blockers}`);
}

phase("Sections");
log(`${sections.length} independent sections, one worktree each`);

const done = await pipeline(
  sections,
  (s) =>
    agent(brief(s, "an isolated git worktree of this repo, created for you"), {
      label: `impl:${s.id}`,
      phase: "Sections",
      schema: OUTCOME,
      isolation: "worktree",
    }),
  (outcome, s) => {
    if (!outcome) return null;
    return agent(
      `Adversarially verify section ${s.id} of ${slug}. The implementing agent claims:

${JSON.stringify(outcome, null, 2)}

Check the claims against reality, not against the claim text:
  1. For each scenario in ${CHANGE_DIR}/specs/ that section ${s.id} owns, is there code or a test that actually satisfies it? Count them.
  2. Did it trip any hard constraint? Look specifically for: a .nix write on a production path, a consumer formatting bytes, a priority integer in operator-facing output, a second inquire dependency, a bare slice where a Listing was required.
  3. Did it close a bead whose work is not actually present in the diff? List those as overclaimed.

Read the worktree at ${
        outcome.worktree || "the reported path"
      } and run \`git diff\` there. Assume the claims are wrong until the code shows otherwise.`,
      { label: `verify:${s.id}`, phase: "Verify", schema: VERIFY },
    ).then((v) => ({ outcome, verdict: v }));
  },
);

const landed = done.filter(Boolean);
const overclaimed = landed.flatMap((d) =>
  (d.verdict && d.verdict.overclaimed) || []
);
const tripped = landed.flatMap((d) =>
  (d.verdict && d.verdict.gatesTripped) || []
);
log(
  `${landed.length} sections verified, ${overclaimed.length} overclaimed beads, ${tripped.length} gates tripped`,
);

phase("Report");
const report = await agent(
  `Write the wave report for ${slug}${epic ? ` (epic ${epic})` : ""}.

SECTION OUTCOMES AND THEIR INDEPENDENT VERDICTS:
${JSON.stringify(landed, null, 2)}

State, in this order and concisely:
  1. What actually landed, per section, with the worktree path and commits.
  2. Beads closed whose work the verifier could not find. These are the dangerous ones.
  3. Hard constraints tripped.
  4. Spec scenarios still unsatisfied.
  5. What the operator should do next, as exact commands.

Do not soften an overclaimed bead into a caveat. Name it.`,
  { label: "report", phase: "Report" },
);

return {
  slug,
  epic,
  sections: landed,
  overclaimed,
  gatesTripped: tripped,
  report,
};
