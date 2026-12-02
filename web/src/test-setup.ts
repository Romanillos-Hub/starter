import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// Each test starts with an empty page and empty storage. (Tests that opt
// into the node environment have neither.)
afterEach(() => {
  if (typeof window === "undefined") return;
  cleanup();
  window.localStorage.clear();
});
