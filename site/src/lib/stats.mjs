// The numbers on the landing page's proof band.
//
// Everything that CAN be derived from the repository is derived at build time —
// a hardcoded count is a count that goes stale, and this project has already
// proved that by carrying three different test counts in three files.
//
// The test count is read from the README's tests badge, which `tests/docs_sync.rs`
// already keeps equal to the real `cargo test --workspace` total on every CI run -
// so the landing page can never drift from it again (it once read 1320 against a
// real 1763). The safety-pass count below is a prose claim about the checker's
// structure rather than a countable thing, so it stays a constant.
import { readFileSync, readdirSync, existsSync } from "node:fs";
import path from "node:path";

/**
 * The passing-test total from the README badge
 * (`.../badge/tests-1763%20passing-brightgreen.svg`).
 */
export function parseTestCount(readme) {
  const m = readme.match(/badge\/tests-(\d+)%20passing/);
  if (!m) {
    throw new Error("README.md: no tests badge (tests-N%20passing) found");
  }
  return Number(m[1]);
}

/** Safety passes in crates/mimz-core/src/checker/. Prose claim, not a file count. */
export const SAFETY_PASSES = 9;

/** The repo root, from site/ — the cwd during `astro build` and `astro dev`. */
function defaultRoot() {
  return path.resolve(process.cwd(), "..");
}

/**
 * The `version` under `[workspace.package]` in Cargo.toml.
 *
 * Cargo.toml contains several `version = "…"` lines (dependency pins among
 * them), so this anchors to the section rather than taking the first match.
 */
export function parseCargoVersion(text) {
  const section = text.split(/^\[workspace\.package\]\s*$/m)[1];
  const m = section && section.match(/^\s*version\s*=\s*"([^"]+)"/m);
  if (!m) {
    throw new Error("Cargo.toml: no version under [workspace.package]");
  }
  return m[1];
}

/** Count *.md in a directory, ignoring README.md (every section's hub). */
function countChapters(dir) {
  if (!existsSync(dir)) return 0;
  return readdirSync(dir).filter(
    (f) => f.endsWith(".md") && f.toLowerCase() !== "readme.md",
  ).length;
}

/** Count *.mimz across every immediate subdirectory of examples/. */
function countExamples(examplesDir) {
  if (!existsSync(examplesDir)) return 0;
  let n = 0;
  for (const entry of readdirSync(examplesDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    n += readdirSync(path.join(examplesDir, entry.name)).filter((f) =>
      f.endsWith(".mimz"),
    ).length;
  }
  return n;
}

export function siteStats(repoRoot = defaultRoot()) {
  const version = parseCargoVersion(
    readFileSync(path.join(repoRoot, "Cargo.toml"), "utf-8"),
  );

  const tests = parseTestCount(
    readFileSync(path.join(repoRoot, "README.md"), "utf-8"),
  );

  const examples = countExamples(path.join(repoRoot, "examples"));

  const chapters =
    countChapters(path.join(repoRoot, "docs/guide")) +
    countChapters(path.join(repoRoot, "docs/guide/stdlib")) +
    countChapters(path.join(repoRoot, "spec")) +
    countChapters(path.join(repoRoot, "site/content/learn")) +
    countChapters(path.join(repoRoot, "site/content/handbook")) +
    countChapters(path.join(repoRoot, "site/content/lab"));

  return {
    version,
    examples,
    chapters,
    tests,
    safetyPasses: SAFETY_PASSES,
  };
}
