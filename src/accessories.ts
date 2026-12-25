import type { AccHat, AccHeadset } from "./types";

/**
 * Crisp deterministic vector SVG accessories drawn in Cool's 600x420 scene coordinates.
 * Head landmarks (measured from `cool-normal.png`):
 *   - Head center X ≈ 298
 *   - Hair crown Y  ≈ 20.2
 *   - Ear centers   ≈ (186, 182) & (412, 182)
 * Mirrors the exact geometry rendered in `app/src-tauri/src/vcam_render.rs`.
 */

export function renderHeadsetSceneSvg(headset: AccHeadset): string {
  if (headset === "none") return "";
  const isMatcha = headset === "matcha";
  const shell = isMatcha ? "#F3F1EC" : "#262A2E";
  const shellHi = isMatcha ? "#FFFFFF" : "#444B52";
  const accent = isMatcha ? "#247356" : "#F07C42";
  const accentGlow = isMatcha ? "#4FB28D" : "#FFA86B";
  const cushion = isMatcha ? "#3A443E" : "#181A1D";
  const ink = "#1B1110";

  return `
    <g data-acc-headset-art="${headset}">
      <!-- Outer bold headband arch sweeping cleanly over Cool's hair crown -->
      <path d="M188,180 C188,52 232,14 299,14 C366,14 410,52 410,180"
            stroke="${ink}" stroke-width="19" stroke-linecap="round" fill="none" />
      <path d="M188,180 C188,52 232,14 299,14 C366,14 410,52 410,180"
            stroke="${shell}" stroke-width="12" stroke-linecap="round" fill="none" />
      <!-- Padded top headband cushion accent -->
      <path d="M248,25 C266,16 332,16 350,25"
            stroke="${accent}" stroke-width="7.5" stroke-linecap="round" fill="none" />
      <path d="M258,20 C274,14 324,14 340,20"
            stroke="${shellHi}" stroke-width="2.2" stroke-linecap="round" fill="none" opacity="0.65" />

      <!-- Left earcup -->
      <g transform="translate(186,184) rotate(-8)">
        <rect x="-18" y="-34" width="36" height="68" rx="16" fill="${shell}" stroke="${ink}" stroke-width="4.2" />
        <rect x="6" y="-28" width="12" height="56" rx="6" fill="${cushion}" stroke="${ink}" stroke-width="3.2" />
        <ellipse cx="-6" cy="0" rx="7.5" ry="18" fill="${accent}" stroke="${ink}" stroke-width="2.6" />
        <ellipse cx="-6" cy="-4" rx="2.6" ry="7.5" fill="${accentGlow}" opacity="0.85" />
      </g>

      <!-- Right earcup -->
      <g transform="translate(412,184) rotate(8)">
        <rect x="-18" y="-34" width="36" height="68" rx="16" fill="${shell}" stroke="${ink}" stroke-width="4.2" />
        <rect x="-18" y="-28" width="12" height="56" rx="6" fill="${cushion}" stroke="${ink}" stroke-width="3.2" />
        <ellipse cx="6" cy="0" rx="7.5" ry="18" fill="${accent}" stroke="${ink}" stroke-width="2.6" />
        <ellipse cx="6" cy="-4" rx="2.6" ry="7.5" fill="${accentGlow}" opacity="0.85" />
      </g>

      <!-- Sleek mic boom pointing gently near left edge of mustache (never covers FS VI!) -->
      <path d="M180,206 Q192,238 232,238" stroke="${ink}" stroke-width="8.5" stroke-linecap="round" fill="none" />
      <path d="M180,206 Q192,238 232,238" stroke="${shell}" stroke-width="3.8" stroke-linecap="round" fill="none" />
      <ellipse cx="236" cy="238" rx="9" ry="6.2" fill="${cushion}" stroke="${ink}" stroke-width="3" />
      <circle cx="240" cy="236.5" r="2.1" fill="${accentGlow}" />
    </g>
  `;
}

export function renderHatSceneSvg(hat: AccHat): string {
  if (hat === "none") return "";
  const ink = "#1B1110";

  if (hat === "beanie") {
    return `
      <g data-acc-hat-art="beanie">
        <!-- Pom-pom -->
        <circle cx="299" cy="11" r="14" fill="#F48F5C" stroke="${ink}" stroke-width="4.2" />
        <path d="M291,6 Q297,2 304,5" stroke="#FFD6BC" stroke-width="2.6" stroke-linecap="round" fill="none" />
        <!-- Knit dome -->
        <path d="M206,82 C208,34 246,16 299,16 C352,16 390,34 392,82 Z"
              fill="#F07C42" stroke="${ink}" stroke-width="4.6" stroke-linejoin="round" />
        <!-- Subtle knit ribs -->
        <path d="M244,27 C238,44 234,62 234,76 M272,19 C268,38 266,58 266,76 M299,17 L299,76 M326,19 C330,38 332,58 332,76 M354,27 C360,44 364,62 364,76"
              stroke="#C95924" stroke-width="2.6" stroke-linecap="round" fill="none" opacity="0.58" />
        <!-- Specular rim -->
        <path d="M236,34 C252,24 276,20 294,20" stroke="#FFB58A" stroke-width="3.6" stroke-linecap="round" fill="none" opacity="0.72" />
        <!-- Folded ribbed cuff -->
        <path d="M198,86 C198,72 222,68 299,68 C376,68 400,72 400,86 L396,102 C384,96 214,96 202,102 Z"
              fill="#D9642A" stroke="${ink}" stroke-width="4.6" stroke-linejoin="round" />
        <path d="M222,74 L220,96 M246,72 L245,95 M272,70 L272,94 M299,69 L299,94 M326,70 L326,94 M352,72 L353,95 M376,74 L378,96"
              stroke="#9D3F14" stroke-width="2.6" stroke-linecap="round" opacity="0.55" />
      </g>
    `;
  }

  if (hat === "crown") {
    return `
      <g data-acc-hat-art="crown" transform="translate(299, 44) rotate(-6)">
        <!-- Golden crown body -->
        <path d="M-54,18 L-62,-26 L-26,0 L0,-38 L26,0 L62,-26 L54,18 C36,26 -36,26 -54,18 Z"
              fill="#F7C23B" stroke="${ink}" stroke-width="4.6" stroke-linejoin="round" />
        <!-- Bottom velvet/gold band -->
        <path d="M-52,10 C-30,17 30,17 52,10 L54,19 C32,26 -32,26 -54,19 Z"
              fill="#D98B14" stroke="${ink}" stroke-width="3.2" stroke-linejoin="round" />
        <!-- Tips orbs -->
        <circle cx="-62" cy="-28" r="6.5" fill="#FFE07D" stroke="${ink}" stroke-width="3.2" />
        <circle cx="0" cy="-40" r="7.5" fill="#FFE07D" stroke="${ink}" stroke-width="3.2" />
        <circle cx="62" cy="-28" r="6.5" fill="#FFE07D" stroke="${ink}" stroke-width="3.2" />
        <!-- Jewels -->
        <circle cx="-24" cy="14" r="5" fill="#E65A4F" stroke="${ink}" stroke-width="2.2" />
        <circle cx="0" cy="15" r="5.8" fill="#4FB28D" stroke="${ink}" stroke-width="2.2" />
        <circle cx="24" cy="14" r="5" fill="#4C93E8" stroke="${ink}" stroke-width="2.2" />
        <!-- Highlight -->
        <path d="M-8,-14 L0,-28" stroke="#FFF4C2" stroke-width="3" stroke-linecap="round" opacity="0.85" />
      </g>
    `;
  }

  if (hat === "catears") {
    return `
      <g data-acc-hat-art="catears">
        <!-- Hairband connecting ears -->
        <path d="M214,76 C236,36 362,36 384,76"
              stroke="${ink}" stroke-width="11" stroke-linecap="round" fill="none" />
        <path d="M214,76 C236,36 362,36 384,76"
              stroke="#2C3034" stroke-width="5.5" stroke-linecap="round" fill="none" />
        <!-- Left cat ear -->
        <g transform="translate(230,44) rotate(-20)">
          <path d="M-30,22 L-4,-32 Q2,-40 8,-30 L28,20 C12,26 -14,27 -30,22 Z"
                fill="#2C3034" stroke="${ink}" stroke-width="4.6" stroke-linejoin="round" />
          <path d="M-16,16 L0,-18 L15,15 C5,18 -6,18 -16,16 Z"
                fill="#F7A7B8" stroke="${ink}" stroke-width="2.4" stroke-linejoin="round" />
        </g>
        <!-- Right cat ear -->
        <g transform="translate(368,44) rotate(20)">
          <path d="M-28,20 L-8,-30 Q-2,-40 4,-32 L30,22 C14,27 -12,26 -28,20 Z"
                fill="#2C3034" stroke="${ink}" stroke-width="4.6" stroke-linejoin="round" />
          <path d="M-15,15 L0,-18 L16,16 C6,18 -5,18 -15,15 Z"
                fill="#F7A7B8" stroke="${ink}" stroke-width="2.4" stroke-linejoin="round" />
        </g>
      </g>
    `;
  }

  return "";
}

export function hatThumbSvg(hat: AccHat): string {
  if (hat === "none") {
    return `<svg viewBox="0 0 48 36" fill="none"><circle cx="24" cy="18" r="11" stroke="currentColor" stroke-width="2.2" opacity="0.55"/><path d="M16 26 32 10" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" opacity="0.7"/></svg>`;
  }
  return `<svg viewBox="185 -4 230 116" fill="none" xmlns="http://www.w3.org/2000/svg">${renderHatSceneSvg(hat)}</svg>`;
}

export function headsetThumbSvg(headset: AccHeadset): string {
  if (headset === "none") {
    return `<svg viewBox="0 0 48 36" fill="none"><circle cx="24" cy="18" r="11" stroke="currentColor" stroke-width="2.2" opacity="0.55"/><path d="M16 26 32 10" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" opacity="0.7"/></svg>`;
  }
  return `<svg viewBox="158 0 282 252" fill="none" xmlns="http://www.w3.org/2000/svg">${renderHeadsetSceneSvg(headset)}</svg>`;
}
