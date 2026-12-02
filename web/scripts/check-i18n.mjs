#!/usr/bin/env node
// Check the translation catalogues (src/i18n/*.json) against each other and
// against the API contract:
//   1. every language has exactly the same keys;
//   2. every message is valid ICU and uses the same values in every language;
//   3. every error slug the API declares (`x-error-slugs` in ../api/openapi/)
//      and every slug the app produces itself (CLIENT_SLUGS) is translated;
//   4. no `errors.*` translation exists for a slug nobody declares: declare
//      it in the spec, or delete the text.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parse as parseIcu } from "@formatjs/icu-messageformat-parser";
import { parse as parseYaml } from "yaml";

const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export function flatten(node, prefix = "", out = {}) {
  for (const [key, value] of Object.entries(node)) {
    const path = prefix ? `${prefix}.${key}` : key;
    if (value && typeof value === "object") flatten(value, path, out);
    else out[path] = value;
  }
  return out;
}

/** Names of the values a message expects, e.g. ["max", "min"]. */
export function icuArguments(message) {
  const names = new Set();
  const walk = (elements) => {
    for (const el of elements) {
      if (el.value !== undefined && el.type !== 0 && el.type !== 7) names.add(el.value);
      if (el.options) for (const option of Object.values(el.options)) walk(option.value);
      if (el.children) walk(el.children);
    }
  };
  walk(parseIcu(message));
  return [...names].sort();
}

export function declaredSlugs(specs) {
  const slugs = new Set();
  for (const spec of specs) {
    for (const slug of spec["x-error-slugs"] ?? []) slugs.add(slug);
    for (const path of Object.values(spec.paths ?? {})) {
      for (const operation of Object.values(path)) {
        for (const slug of operation?.["x-error-slugs"] ?? []) slugs.add(slug);
      }
    }
  }
  return slugs;
}

export function check(catalogues, slugs) {
  const problems = [];
  const locales = Object.keys(catalogues);
  const flat = Object.fromEntries(locales.map((l) => [l, flatten(catalogues[l])]));
  const allKeys = new Set(locales.flatMap((l) => Object.keys(flat[l])));

  for (const key of [...allKeys].sort()) {
    const args = {};
    for (const locale of locales) {
      const message = flat[locale][key];
      if (message === undefined) {
        problems.push(`${locale}: missing "${key}"`);
        continue;
      }
      try {
        args[locale] = icuArguments(message).join(", ");
      } catch (error) {
        problems.push(`${locale}: "${key}" is not valid ICU: ${error.message}`);
      }
    }
    const distinct = new Set(Object.values(args));
    if (distinct.size > 1) {
      const detail = Object.entries(args).map(([l, a]) => `${l} uses {${a}}`);
      problems.push(`"${key}" takes different values per language: ${detail.join("; ")}`);
    }
  }

  for (const slug of [...slugs].sort()) {
    for (const locale of locales) {
      if (flat[locale][`errors.${slug}`] === undefined) {
        problems.push(`${locale}: no translation for error slug "${slug}" (key "errors.${slug}")`);
      }
    }
  }
  for (const key of [...allKeys].sort()) {
    if (key.startsWith("errors.") && !slugs.has(key.slice("errors.".length))) {
      problems.push(`"${key}" translates a slug that no spec in api/openapi/ declares in x-error-slugs`);
    }
  }
  return problems;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const dir = join(web, "src/i18n");
  const catalogues = Object.fromEntries(
    readdirSync(dir)
      .filter((f) => f.endsWith(".json"))
      .map((f) => [f.replace(".json", ""), JSON.parse(readFileSync(join(dir, f), "utf8"))]),
  );
  const specDir = resolve(web, "../api/openapi");
  const specs = readdirSync(specDir)
    .filter((f) => /\.ya?ml$/.test(f))
    .map((f) => parseYaml(readFileSync(join(specDir, f), "utf8")));
  const slugs = declaredSlugs(specs);
  const client = readFileSync(join(web, "src/api/errors.ts"), "utf8").match(/CLIENT_SLUGS = \[([^\]]*)\]/);
  for (const [, slug] of (client?.[1] ?? "").matchAll(/"([^"]+)"/g)) slugs.add(slug);

  const problems = check(catalogues, slugs);
  if (problems.length > 0) {
    console.error(`check-i18n: ${problems.length} problem(s)\n${problems.map((p) => `  - ${p}`).join("\n")}`);
    process.exit(1);
  }
  console.log(
    `check-i18n: ${Object.keys(catalogues).join(", ")} agree; ${slugs.size} error slugs translated`,
  );
}
