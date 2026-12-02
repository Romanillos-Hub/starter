#!/usr/bin/env node
// Generate TypeScript types from every spec in ../api/openapi/ into
// src/api/<context>.d.ts. The YAML is the contract (hub-backend, openapi.md):
// it is edited first, and this output is committed and never edited.
//
//   node scripts/gen-api.mjs           write the files
//   node scripts/gen-api.mjs --check   fail if a committed file is stale
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const specs = resolve(web, "../api/openapi");
const out = join(web, "src/api");
const check = process.argv.includes("--check");
const bin = join(web, "node_modules/.bin/openapi-typescript");

const files = existsSync(specs) ? readdirSync(specs).filter((f) => /\.ya?ml$/.test(f)) : [];
if (files.length === 0) {
  console.error(`gen-api: no specs in ${specs}`);
  process.exit(1);
}

const stale = [];
const tmp = check ? mkdtempSync(join(tmpdir(), "gen-api-")) : null;
for (const file of files) {
  const name = `${basename(file).replace(/\.ya?ml$/, "")}.d.ts`;
  const target = join(tmp ?? out, name);
  execFileSync(bin, [join(specs, file), "-o", target], { stdio: ["ignore", "ignore", "inherit"] });
  if (check) {
    const committed = join(out, name);
    if (!existsSync(committed) || readFileSync(committed, "utf8") !== readFileSync(target, "utf8")) {
      stale.push(name);
    }
  } else {
    console.log(`gen-api: src/api/${name}`);
  }
}
if (tmp) rmSync(tmp, { recursive: true });
if (stale.length > 0) {
  console.error(`gen-api: stale: ${stale.join(", ")}. Run \`pnpm gen\` and commit the result.`);
  process.exit(1);
}
if (check) console.log("gen-api: up to date");
