#!/usr/bin/env node
// Rewrite a shadcn/ui component from shadcn's colour vocabulary to the
// brand's roles, so the design system speaks one language (the one in
// ../brand/tokens.css and in src/ui/theme.css).
//
//   node scripts/shadcn-roles.mjs src/ui/select.tsx ...
//
// This does the mechanical part. It cannot judge the look: after it, read
// the component, fix sizes (controls are h-control, targets min-h-hit), and
// run `pnpm check:rules`, which fails on anything left over.
import { readFileSync, writeFileSync } from "node:fs";

// shadcn name -> brand role. Longest names first, so `muted-foreground` is
// not read as `muted`. `accent` in shadcn is a quiet hover fill; in the brand
// it is the loud accent colour, which is why this must run exactly once per
// file, right after `shadcn add`.
export const ROLES = [
  ["destructive-foreground", "on-danger"],
  ["secondary-foreground", "text"],
  ["primary-foreground", "on-primary"],
  ["popover-foreground", "text"],
  ["accent-foreground", "text"],
  ["muted-foreground", "text-muted"],
  ["card-foreground", "text"],
  ["destructive", "danger"],
  ["background", "bg"],
  ["foreground", "text"],
  ["secondary", "subtle"],
  ["popover", "surface-raised"],
  ["accent", "subtle"],
  ["muted", "subtle"],
  ["input", "border-strong"],
  ["card", "surface"],
  ["ring", "focus"],
  ["primary", "primary"],
  ["border", "border"],
];

const COLOUR_UTILITIES =
  "bg|text|border(?:-[trblxyse])?|ring(?:-offset)?|outline|fill|stroke|from|via|to|divide|decoration|placeholder|caret|shadow";
const RADII = { xs: "sm", sm: "sm", md: "md", lg: "lg", xl: "lg", "2xl": "lg", "3xl": "lg", "4xl": "full" };

export function toRoles(source) {
  let out = source;

  // 1. Dark-mode overrides go: every role already flips with the colour
  //    scheme (light-dark() in tokens.css). A class token is anything
  //    between spaces or quotes; drop those with a `dark:` variant.
  out = out.replace(/(?<=[\s"'`])(?:[^\s"'`]*:)?dark:[^\s"'`]+/g, "");

  // 2. Colour utilities: bg-muted-foreground/50 -> bg-text-muted/50.
  const names = ROLES.map(([from]) => from).join("|");
  const utility = new RegExp(`(?<=[\\s"'\`:!])(${COLOUR_UTILITIES})-(${names})(?=[\\s"'\`/!])`, "g");
  out = out.replace(utility, (_, util, name) => `${util}-${role(name)}`);

  // 3. Raw variables: var(--popover) -> var(--color-surface-raised).
  out = out.replace(new RegExp(`var\\(--(${names})\\)`, "g"), (_, name) => `var(--color-${role(name)})`);
  out = out.replace(/var\(--radius-md\)/g, "var(--radius)");

  // 4. Radii the brand does not have fold into the nearest one it has.
  out = out.replace(
    /(?<=[\s"'`:])rounded(-[trblse]{1,2})?-(xs|sm|md|lg|xl|2xl|3xl|4xl)(?=[\s"'`!])/g,
    (_, side = "", size) => `rounded${side}-${RADII[size]}`,
  );

  // 5. One elevation.
  out = out.replace(/(?<=[\s"'`:])shadow-(?:2xs|xs|sm|md|lg|xl|2xl)(?=[\s"'`!])/g, "shadow-raised");

  // 6. Focus is one recipe everywhere: a solid 2px outline in the focus
  //    role. shadcn's translucent ring does not reach 3:1 on every surface.
  out = out.replace(/(["'`])((?:(?!\1)[^\n])*)\1/g, (literal, quote, body) => {
    if (!/focus-visible:ring-(?:3|\[3px\])/.test(body)) return literal;
    const fixed = body
      .replace(
        /(?<=^|\s)(\S*:)?focus-visible:ring-(?:3|\[3px\])(?=\s|$)/g,
        "$1focus-visible:outline-2 $1focus-visible:outline-offset-2",
      )
      .replace(/(?<=^|\s)(\S*:)?focus-visible:ring-focus\/50(?=\s|$)/g, "$1focus-visible:outline-focus")
      .replace(/(?<=^|\s)(\S*:)?focus-visible:border-focus(?=\s|$)/g, "")
      .replace(/(?<=^|\s)outline-none(?=\s|$)/g, "");
    return `${quote}${fixed}${quote}`;
  });

  // 7. The veil behind overlays, and directives that mean nothing here.
  out = out.replace(/(?<=[\s"'`:])bg-black\/\d+(?=[\s"'`!])/g, "bg-scrim");
  out = out.replace(/^["']use client["'];?\n+/, "");

  // 8. Tidy what the removals left behind, inside string literals only.
  out = out.replace(/(["'`])((?:(?!\1)[^\n])*)\1/g, (literal, quote, body) =>
    / {2,}|^ | $/.test(body) && /[a-z]-[a-z]/.test(body)
      ? `${quote}${body.replace(/ {2,}/g, " ").trim()}${quote}`
      : literal,
  );

  // 9. The kit lives in src/ui.
  out = out.replace(/@\/components\/ui\//g, "@/ui/");
  return out;
}

function role(name) {
  return ROLES.find(([from]) => from === name)[1];
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const files = process.argv.slice(2);
  if (files.length === 0) {
    console.error("usage: shadcn-roles.mjs <file>...");
    process.exit(1);
  }
  for (const file of files) {
    const before = readFileSync(file, "utf8");
    const after = toRoles(before);
    if (after !== before) writeFileSync(file, after);
    console.log(`${after === before ? "unchanged" : "rewritten"}: ${file}`);
  }
}
