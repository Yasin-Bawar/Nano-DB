#!/usr/bin/env node
// Set the release version everywhere it is written down.
//
//     node scripts/set-version.mjs 1.0.1
//
// The version lives in five files across the two applications, and the
// updater compares what a shop is running against what the manifest offers —
// so a copy missed here is a build that never updates, or one that offers an
// update to itself. Run this, commit, then push the tag.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const version = process.argv[2];

if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
  console.error("usage: node scripts/set-version.mjs <major.minor.patch>");
  process.exit(1);
}

/** Replace the first match, insisting there was exactly one. */
function edit(relative, pattern, replacement) {
  const path = join(root, relative);
  const before = readFileSync(path, "utf8");
  const matches = before.match(pattern);
  if (!matches || matches.length !== 1) {
    console.error(`${relative}: expected one version to replace, found ${matches?.length ?? 0}`);
    process.exit(1);
  }
  const after = before.replace(pattern, replacement);
  if (after !== before) {
    writeFileSync(path, after);
    console.log(`  ${relative}`);
  }
}

console.log(`Setting version ${version} in:`);

// The Rust workspace, which both `src-tauri` crates inherit.
edit("Cargo.toml", /^version = "\d+\.\d+\.\d+"$/m, `version = "${version}"`);

for (const app of ["desktop", "parts"]) {
  edit(`apps/${app}/package.json`, /^  "version": "\d+\.\d+\.\d+",$/m, `  "version": "${version}",`);
  edit(`apps/${app}/src-tauri/tauri.conf.json`, /^  "version": "\d+\.\d+\.\d+",$/m, `  "version": "${version}",`);
}

console.log(`\nNext:\n  git commit -am "Release ${version}"\n  git tag v${version} && git push --follow-tags`);
