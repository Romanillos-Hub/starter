# RomanillosHub brand

<!-- Written by the hub-brand skill. Keep it to two screens. Tokens: ./tokens.css · Marks: ./marks/ · Preview: ./preview.html -->

**Relationship:** hub brand. RomanillosHub is a personal studio. Its brand appears on its own site, the GitHub profile, READMEs, and as the "por RomanillosHub" mark on related projects. Each project chooses whether it is paired, related or independent (see `.claude/skills/hub-brand/SKILL.md`).
**Languages:** es, en · default es

## Positioning

For          people and small organisations who find one of its projects (Akela and what comes next)
who          judge a small project by whether it looks maintained, honest and made with care,
RomanillosHub is a one-person studio from Romanillos de Medinaceli (Soria, about 20 people) that makes small, open, well-made software, slowly.

Hard to copy because: the place and the person behind it. Nothing else yet.

## Personality

- **Artesano** (crafted), not rústico: made by hand and with care, yet modern software, not nostalgia.
- **Tranquilo** (calm), not apagado: quiet greens and a lot of space, plus one electric-pink spark.
- **Honesto**, not modesto de pega: says what works, what doesn't and what is still missing, without false modesty or hype.

## Voice

| scale | position | example |
|---|---|---|
| casual ↔ formal | casual; tú to the reader | "Si lo usas en tu asociación, cuéntamelo." |
| warm ↔ neutral | warm, brief | "Hecho en Romanillos de Medinaceli, con calma." |
| playful ↔ serious | serious, with a light touch | "Funciona, pero aún no lo usaría para cobrar cuotas." |
| plain ↔ expert | plain; technical only where the reader is technical (READMEs, changelogs) | "Rust, SQLite o Postgres, y una imagen Docker." |

**We say:** proyecto, hecho a mano, pequeño, abierto, código, Romanillos, el pueblo, despacio, personas, yo / I.
**We avoid:** soluciones, ecosistema, disruptivo, potenciar / empoderar, "nosotros" / "we", generic masculine ("usuarios", "todos", "los interesados"), startup talk ("escalar", "pivotar"), "¡Ups!", emoji in copy.
**Writing rules:**
- First person singular, informal: the studio speaks as "yo" ("he hecho", "estoy probando") and calls the reader tú. English: I / you. Same rule in Akela.
- **Gender (non-negotiable; same rule in Akela):**
  1. Prefer words without gender: *personas*, *equipo*, *familias*, *quien*, *cada persona* ("las personas que lo usan", not "los usuarios").
  2. Where no gender-free word exists, use the feminine: "Bienvenida", "una socia".
  3. Plurals: a neutral plural first (*personas*, *familias*, *equipo*); if the language has none, the feminine plural (*socias*, *monitoras*, *todas*).
  4. No @, x or -e forms, and never the generic masculine. English: gender-free words and singular *they*.
- Sentence case in both languages; no Title Case in English headings.
- No exclamation marks. No emoji. Short sentences.
- Numbers and dates follow the locale: es `1.234,50`, `29/11/2026`; en `1,234.50`, `29 Nov 2026`.
- Say what is unfinished. A project page lists its state (idea, beta, stable) before its features.

### UI copy (hub site, READMEs, project pages)

| element | rule | es | en |
|---|---|---|---|
| Buttons / links | verb first, the outcome | "Ver el código" | "View the code" |
| Empty states | what will be here + when, if known | "Aún no hay nada publicado aquí. Vuelve en unos días." | "Nothing published here yet. Check back in a few days." |
| Errors | what happened, why if known, what to do; no apologies | "No se ha podido cargar la lista de proyectos. Prueba otra vez en un minuto." | "Couldn't load the project list. Try again in a minute." |
| Destructive confirm | name the thing and the consequence | "¿Archivar «Akela»? Dejará de aparecer en la portada." → [Archivar] | "Archive 'Akela'? It will no longer appear on the home page." → [Archive] |
| Success | short or nothing | "Enviado" | "Sent" |
| Status of a project | honest label + one line | "Beta: úsalo para probar, no para tus datos reales." | "Beta: try it out, but not with real data yet." |

**Before → after**

1. "Soluciones digitales innovadoras para tu organización 🚀" → "Software pequeño y abierto, hecho en un pueblo de Soria."
2. "¡Ups! Algo salió mal." → "No se ha podido cargar la página. Prueba otra vez; si sigue fallando, abre un issue."
3. "Somos un equipo apasionado por la tecnología" → "Soy una persona que hace software con calma desde Romanillos de Medinaceli."

## Visual

- **Direction:** Sabinar + electric pink. The juniper woods (*sabinares*) and frost of the Soria plateau give quiet greens and cool neutrals; one hot-pink spark, the star over the village, keeps it from being sleepy.
- **Colour:** brand sabina green `oklch(0.40 0.06 175)` ≈ `#1D5246` (dark mode `#90CDB7`). Accent electric pink `oklch(0.62 0.235 357)` ≈ `#E92588` (dark `#F76FA6`). Use it rarely: the star, link underlines, the focus ring, "nuevo" pills. Never body text or large fills. Danger is shifted toward orange (hue 38) so errors never look like the accent; always pair status with an icon or a word. Roles in `tokens.css`.
- **Type:** Bricolage Grotesque (headings, 700, tracking -0.025em, lg and up) / Inter (UI and body) / JetBrains Mono (code, versions, paths). All OFL.
- **Shape:** radius 8px (6 / 12); default density, generous whitespace.
- **Marks:** the skyline of Romanillos de Medinaceli: houses climbing to the church of San Miguel (tower with a window) on the horizon of the páramo, under a star. One idea: a small place under a big sky.
  - `symbol.svg`: one colour (currentColor). Inline it and set `--rh-star: var(--color-accent)` for the pink star.
  - `symbol-color.svg`: brand colours with light/dark built in, for READMEs, avatars and `<img>`.
  - `favicon.svg`: simplified for 16-32 px (no window, thicker ground, bigger star).
  - `wordmark.svg`: symbol + "RomanillosHub", outlined.
  - `endorsement-es.svg` / `endorsement-en.svg`: "por / by RomanillosHub" for related projects. Set currentColor to the project's own `--color-text-muted` (or `--color-text`); never recolour the project around it.
  - Grounds: bg and surface in both themes; on `--color-primary` use `--color-on-primary` for the whole mark (the pink star disappears into the green there).
  - App icons, PNG/ICO favicons and web manifest in `icons/` (see its README).
  - Status: v1 final; wordmark outlined (Bricolage Grotesque 700, opsz 24, no kerning applied).
- **Principles:**
  1. One spark: pink appears once or twice per screen, never as a fill behind text.
  2. Space is part of the brand: fewer things, more room, like the páramo.
  3. Show the state: a project's maturity is visible before its features.

## Open

- Name not checked for trademarks or domains (romanillos.dev, romanilloshub.com, etc.). Run web searches before buying a domain.
- Endorsement placement in each related project is up to that project (Akela: footer, about page, README).
- The symbol depicts the church's tower with a window from the skyline the user described; check it against a photo of San Miguel and adjust if it really has a bell gable.

## Decisions log

- 2026-11-29: Voice: first person singular, informal, for both RomanillosHub and Akela. Gender rule: gender-free words first, feminine when there is none; neutral plurals, feminine plural when there is none. This is the user's decision and is not open to debate.
- 2026-11-29: Favicon set, app icons and web manifest exported to `icons/`. The user asked for them.
- 2026-11-29: Brand v1 written: tokens, symbol, favicon, outlined wordmark, es/en endorsement marks. The user asked to finish the hub brand and then add the mark to Akela.
- 2026-11-29: Palette: Sabinar greens + electric pink (option 1 of round four), chosen over heather (Brezo) and over pink + purple. The user's pick, wanting more punch than the muted pinks. Purple was dropped because it nears Akela's violet.
- 2026-11-29: Type: Bricolage Grotesque / Inter (T2), chosen over Newsreader/Hanken and Manrope. The user found Instrument Serif/Sans (round one) ugly.
- 2026-11-29: Symbol: V1, the village skyline (S3) with a window in the church tower. The user liked the round-one Páramo horizon and star, but wanted the village in it.
- 2026-11-29: "Romanillos" = Romanillos de Medinaceli (Soria), the user's village. The brand draws on the place: skyline, páramo, sabinares.
- 2026-11-29: Personality: crafted, calm, honest. Languages: es default, en. Avoid: corporate/agency and techbro/neon. These are the user's answers.
