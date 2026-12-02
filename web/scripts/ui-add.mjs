#!/usr/bin/env node
// Add a shadcn/ui component (Base UI flavour) to the design system and
// convert it to brand roles in the same step:
//
//   pnpm ui:add select tabs
//
// The conversion must happen exactly once, right after the files arrive,
// because shadcn's `accent` and the brand's `accent` mean different things.
// Then review the component by hand (see references/ui.md of the skill).
import { execFileSync } from "node:child_process";
import { readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const ui = join(web, "src/ui");
const names = process.argv.slice(2);
if (names.length === 0) {
  console.error("usage: pnpm ui:add <component>...");
  process.exit(1);
}

const snapshot = () =>
  new Map(
    readdirSync(ui)
      .filter((f) => f.endsWith(".tsx"))
      .map((f) => [f, statSync(join(ui, f)).mtimeMs]),
  );
const before = snapshot();
// Existing components are ours now: shadcn skips them unless told otherwise.
// It still ASKS before overwriting one a new component depends on (sheet
// needs button), and would wait forever: every such question is answered
// "no" here.
execFileSync(join(web, "node_modules/.bin/shadcn"), ["add", ...names, "--yes"], {
  cwd: web,
  input: "n\n".repeat(50),
  stdio: ["pipe", "inherit", "inherit"],
});
const added = [...snapshot()]
  .filter(([file, mtime]) => before.get(file) !== mtime)
  .map(([file]) => join(ui, file));

if (added.length === 0) {
  console.log("ui:add: nothing new (components that already exist are kept as they are).");
  process.exit(0);
}
execFileSync("node", [join(web, "scripts/shadcn-roles.mjs"), ...added], { stdio: "inherit" });
execFileSync(join(web, "node_modules/.bin/biome"), ["format", "--write", ...added], {
  cwd: web,
  stdio: "inherit",
});
console.log("\nui:add: now review each file by hand, then run `pnpm check:rules`.");
