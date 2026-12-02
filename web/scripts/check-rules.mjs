#!/usr/bin/env node
// The structural rules of a hub frontend, as a check that fails with the
// file, the line and what to do instead. It reads source text; it is a net
// for honest mistakes, not a proof.
//
//   R1 look      Only brand roles. No Tailwind palette, no shadcn names, no
//                raw colours, no dark: overrides, no size/radius/shadow the
//                brand does not define.
//   R2 controls  Interactive elements come from src/ui. A feature never
//                styles its own <button> or makes a <div> clickable.
//   R3 layers    ui knows no data and no copy; api knows no screens; a
//                feature never imports another feature; routes are the only
//                place where features meet.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const PALETTE =
  "slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose";
const COLOUR_UTIL =
  "bg|text|border(?:-[trblxyse])?|ring(?:-offset)?|outline|fill|stroke|from|via|to|divide|decoration|placeholder|caret|shadow";
const SHADCN =
  "background|foreground|card|popover|secondary|muted|destructive|input|ring|sidebar|chart-\\d|[a-z]+-foreground";
const B = "(?<=[\\s\"'`:!])"; // start of a class token
const E = "(?=[\\s\"'`/!])"; // end of a class name

const LOOK = [
  [
    new RegExp(`${B}(?:${COLOUR_UTIL})-(?:(?:${PALETTE})-\\d{2,3}|white|black)${E}`),
    "Tailwind palette colour: use a brand role (bg-surface, text-text-muted...)",
  ],
  [
    new RegExp(`${B}(?:${COLOUR_UTIL})-(?:${SHADCN})${E}`),
    "shadcn colour name: run scripts/shadcn-roles.mjs on this file, or write the brand role",
  ],
  [
    new RegExp(`${B}(?:${COLOUR_UTIL})-\\[(?:#|rgb|hsl|oklch|oklab|color-mix)`),
    "raw colour in a class: use a brand role; if none fits, the brand is missing one",
  ],
  [
    /(?<![&\w])#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})\b(?![-\w])/,
    "hex colour: use a brand role",
  ],
  [
    /(?<=[\s"'`:])dark:[a-z[]/,
    "dark: override: roles already change with the colour scheme (light-dark() in tokens.css)",
  ],
  [new RegExp(`${B}shadow-(?:2xs|xs|sm|md|lg|xl|2xl)${E}`), "the brand has one elevation: shadow-raised"],
  [
    new RegExp(`${B}rounded(?:-[trblse]{1,2})?-(?:xs|xl|2xl|3xl|4xl)${E}`),
    "the brand's radii are rounded-sm, rounded-md, rounded-lg and rounded-full",
  ],
  [new RegExp(`${B}text-[4-9]xl${E}`), "the brand's type scale ends at text-3xl"],
  [
    new RegExp(`${B}font-(?:serif|semibold|extrabold|black|light|thin)${E}`),
    "the brand's fonts are font-text, font-display, font-mono; weights are font-normal, font-medium, font-bold",
  ],
];

const CONTROLS = [
  [
    /<(?:button|input|select|textarea|dialog)[\s>/]/,
    "raw control: use the component from @/ui (add it there if it is missing: pnpm ui:add)",
  ],
  [
    /<(?:div|span|li|p|td|tr|section|article)\b[^>]*\bonClick=/,
    "click handler on a non-interactive element: use Button from @/ui, or a router Link",
  ],
];

const LAYERS = {
  ui: [
    /^@\/(?:api|i18n|features|routes)\b/,
    "src/ui holds no data and no copy: pass text and handlers in as props",
  ],
  api: [/^@\/(?:ui|features|routes|i18n)\b/, "src/api knows nothing about screens"],
  lib: [/^@\/(?:ui|features|routes|api|i18n)\b/, "src/lib is plain helpers with no app dependencies"],
  i18n: [/^@\/(?:ui|features|routes)\b/, "src/i18n knows nothing about screens"],
};

/** Returns [{ line, rule, message }] for one file's text. `path` is relative to src/. */
export function checkFile(path, text) {
  const found = [];
  const lines = text.split("\n");
  const area = path.split("/")[0];
  const isCode = /\.(tsx?|css)$/.test(path);
  const isTest = /\.test\.tsx?$/.test(path);
  if (!isCode || path === "ui/theme.css" || path.endsWith(".gen.ts") || path.endsWith(".d.ts")) return found;

  lines.forEach((line, index) => {
    const report = (rule, message) => found.push({ line: index + 1, rule, message });
    if (/^\s*(?:\/\/|\*|\/\*)/.test(line)) return;

    for (const [pattern, message] of LOOK) if (pattern.test(line)) report("R1 look", message);

    if (area !== "ui" && path.endsWith(".tsx") && !isTest) {
      for (const [pattern, message] of CONTROLS) if (pattern.test(line)) report("R2 controls", message);
    }

    const imported = line.match(/(?:from|import)\s+["']([^"']+)["']/)?.[1];
    if (imported) {
      const layer = LAYERS[area];
      if (layer?.[0].test(imported)) report("R3 layers", layer[1]);
      if (area === "features") {
        const own = path.split("/")[1];
        const other = imported.match(/^@\/features\/([^/]+)/)?.[1];
        if (other && other !== own) {
          report(
            "R3 layers",
            `feature "${own}" imports feature "${other}": move what they share to src/api or src/lib, or compose them in a route`,
          );
        }
        if (/^@\/routes\b/.test(imported))
          report("R3 layers", "a feature does not know its routes: take callbacks as props");
        if (/^\.\.\/\.\.\//.test(imported))
          report("R3 layers", "import across folders with @/, so this check can see it");
      }
    }
  });
  return found;
}

function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? walk(path) : [path];
  });
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const src = resolve(dirname(fileURLToPath(import.meta.url)), "../src");
  let count = 0;
  for (const file of walk(src)) {
    const path = relative(src, file);
    for (const { line, rule, message } of checkFile(path, readFileSync(file, "utf8"))) {
      console.error(`src/${path}:${line}  [${rule}] ${message}`);
      count += 1;
    }
  }
  if (count > 0) {
    console.error(`\ncheck-rules: ${count} problem(s)`);
    process.exit(1);
  }
  console.log("check-rules: look, controls and layers are clean");
}
