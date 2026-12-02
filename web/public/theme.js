// The person's light/dark choice, applied before the first paint.
//
// Loaded by index.html as a classic, blocking script in <head>, from this
// origin: the security policy allows no inline script, and a module script
// would run only after the page was parsed (and maybe painted in the wrong
// theme). Kept tiny and dependency-free. src/lib/theme.ts owns the
// preference after start; both use the same key and values
// (theme.test.ts checks that they agree).
(() => {
  try {
    const choice = window.localStorage.getItem("hub.theme");
    if (choice === "light" || choice === "dark") document.documentElement.dataset.theme = choice;
  } catch {
    // Storage blocked: follow the system.
  }
})();
