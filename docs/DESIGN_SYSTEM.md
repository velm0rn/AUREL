# Design system

Quiet, exact, quick. The web page is the content; AUREL stays out of its way.

Colours and timing: `assets/themes/tokens.css`. Layout: `crates/aurel/ui/app.css`.
After any colour change run `python tools/check_contrast.py`: it tests text at 4.5:1 over the brightest and darkest desktop.

## Rules

- Flat. No shadows, no borders, no gradients. Depth comes from two surfaces: the window (`--shell`) and the page (`--page`).
- Windows does the blur, behind the window and behind popups. Nothing inside the UI adds its own.
- Controls are a light fill (`--control`) that gets one step stronger on hover.
- One accent, blue, for focus, loading, switches and the main button. Otherwise only real logos and site icons have colour.
- The signature is the horizon: the logo's line, drawn under the toolbar while a page loads. Do not add a second one.

## Sizes

| Thing | Size | Radius |
| --- | --- | --- |
| Tabs, address bar, buttons | 32 px | 8 |
| Icon buttons | 28 px | 6 |
| Search bar on a new tab | 44 px | 12 |
| List rows | 40 px, 32 in popups | 8, 6 |
| Page frame | | 10 |

Spacing is in steps of 4, with 2 inside dense lists. Icons are Lucide, 16 px, stroke 1.75. Type is Segoe UI Variable: 13/20 text, 12/16 details,
15 search bar, 22/28 semibold page titles. Nothing else is bold.

## Motion

One curve, `--ease`: a critically damped spring, so things start fast and land softly without bouncing. Use `move()`, `flip()` and `rise()`
from `shared.js`; they do nothing when Windows animations are off. Motion shows where something went: the highlight slides between tabs,
tabs close the gap, a theme spreads from the click. Nothing moves on its own.
