# FlowKVM — logo usage

![FlowKVM](../assets/brand/flowkvm-horizontal.svg)

**The mark — "Bridge".** A larger panel (the host PC) and a smaller one (the laptop) joined by a
single liquid neck. Two machines, one desk; input flows across without arrows.

## Files (`assets/brand/`)

| File | Use |
|---|---|
| `flowkvm-symbol.svg` | Symbol, ink. Default from 32 px up |
| `flowkvm-symbol-small.svg` | Small-size cut (wider gap, deeper neck). Use at 16–31 px |
| `flowkvm-symbol-lime.svg` | Symbol in lime, for dark backgrounds only |
| `flowkvm-horizontal.svg` | Primary lockup, ink on light |
| `flowkvm-horizontal-reversed.svg` | Lime symbol + paper wordmark, transparent, for dark backgrounds |
| `flowkvm-horizontal-on-dark.svg` | Same, with ink background baked in |
| `flowkvm-stacked.svg`, `flowkvm-stacked-on-dark.svg` | Stacked lockup for square spaces |
| `flowkvm-wordmark.svg` | Wordmark alone |
| `flowkvm-app-icon.svg` / `-small.svg` | Ink symbol on lime rounded tile (1024 master) |

All artwork is pure paths: no live text, rasters, filters or masks.

In the app: `apps/desktop/src-tauri/icons/` is generated from `flowkvm-app-icon.svg`, except
`icon.ico` and `32x32.png`, whose 16–48 px frames come from `flowkvm-app-icon-small.svg`
(the small-size cut). The sidebar uses `flowkvm-horizontal-reversed.svg`.

## Colour

| | HEX | RGB | CMYK (approx.) | Pantone (nearest, verify on a swatch) |
|---|---|---|---|---|
| **Lime** | `#CFFF1A` | 207 255 26 | 19 0 90 0 | 389 C |
| **Ink** | `#141414` | 20 20 20 | 70 60 60 90 | Neutral Black C |
| **Paper** | `#F4F4EF` | 244 244 239 | 3 2 5 0 | — |

- Lime on ink has a contrast ratio of about 16:1. **Never put lime on white or paper**: the ratio is about 1.1:1 and the mark disappears.
- On light backgrounds use the ink version. On dark backgrounds use lime (symbol) and paper (wordmark).
- Single-colour jobs (engraving, embroidery, fax-grade print) use solid ink or solid white.

## Typography

Wordmark: **Inter SemiBold**, tracking −1.2 %, outlined (SIL Open Font License, so logo use is allowed).
UI text stays in the app's Segoe UI stack. Don't recreate the wordmark from live text.

## Clear space and sizes

- **Clear space:** keep a margin of *x* on every side, where *x* = half the width of the laptop panel
  (≈ 20 % of the symbol width).
- **Minimum size:** use the symbol from 16 px, switching to `-small` below 32 px. The horizontal lockup
  needs at least 96 px of width on screen and 25 mm in print.
- **Lockup proportions:** symbol height = 1.25 × cap height; gap = 0.55 × cap height. Don't adjust.

## Don't

- Recolour the two panels differently, add gradients, outlines, shadows or glow.
- Stretch, rotate, mirror (the bigger panel stays on the left) or reflow the panels vertically.
- Close the neck or turn it into a straight bar. The pinch is the idea.
- Put lime on light backgrounds, or place the mark on busy photos without an ink plate.
- Retype "FlowKVM" in another font next to the symbol.

## Open items

- Trademark search on the name and mark (note: Logitech "Flow" exists in the same space).
