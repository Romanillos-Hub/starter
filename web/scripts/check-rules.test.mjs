import { expect, test } from "vitest";
import { checkFile } from "./check-rules.mjs";

const rules = (path, text) => checkFile(path, text).map((p) => p.rule);

test("R1: anything that is not a brand role is reported", () => {
  for (const bad of [
    `<p className="bg-red-500" />`,
    `<p className="hover:text-white" />`,
    `<p className="text-muted-foreground" />`,
    `<p className="bg-[#ff0000]" />`,
    `<p style={{ color: "#fff" }} />`,
    `<p className="bg-surface dark:bg-bg" />`,
    `<p className="shadow-lg" />`,
    `<p className="rounded-2xl" />`,
    `<p className="text-5xl font-semibold" />`,
  ]) {
    expect(rules("features/a/X.tsx", bad), bad).toContain("R1 look");
  }
});

test("R1: brand roles and ordinary utilities pass", () => {
  const good = `<p id="#top" className="border bg-surface text-text-muted ring-focus/50 rounded-lg shadow-raised text-sm text-center border-t-2 hover:bg-primary-hover" />`;
  expect(rules("features/a/X.tsx", good)).toEqual([]);
});

test("R2: controls come from the design system, except inside it", () => {
  expect(rules("features/a/X.tsx", `<button type="button">x</button>`)).toEqual(["R2 controls"]);
  expect(rules("features/a/X.tsx", `<div className="p-2" onClick={go} />`)).toEqual(["R2 controls"]);
  expect(rules("routes/x.tsx", `<input />`)).toEqual(["R2 controls"]);
  expect(rules("ui/button.tsx", `<button type="button">x</button>`)).toEqual([]);
  expect(rules("features/a/X.tsx", `<Button onClick={go} />`)).toEqual([]);
});

test("R3: layers", () => {
  expect(rules("features/a/X.tsx", `import { y } from "@/features/b/y";`)).toEqual(["R3 layers"]);
  expect(rules("features/a/X.tsx", `import { y } from "@/features/a/y";`)).toEqual([]);
  expect(rules("features/a/X.tsx", `import { y } from "../../routes/y";`)).toEqual(["R3 layers"]);
  expect(rules("ui/button.tsx", `import { useTranslation } from "@/i18n";`)).toEqual(["R3 layers"]);
  expect(rules("ui/button.tsx", `import { session } from "@/api";`)).toEqual(["R3 layers"]);
  expect(rules("api/client.ts", `import { Button } from "@/ui/button";`)).toEqual(["R3 layers"]);
  expect(
    rules("routes/a.tsx", `import { A } from "@/features/a/A";\nimport { B } from "@/features/b/B";`),
  ).toEqual([]);
});
