import deskKeymapRaw from "../public/layers/desk-keymap.json";
import { accSceneImgStyle, getAccItem } from "./accessories";
import {
  type AccCustomLayer,
  type AccExtra,
  type AccGlasses,
  type AccHat,
  type AccHeadset,
  type AccMask,
  type AccWings,
  type KeycapLabelDir,
  type KeyboardSide,
  type TapStyle,
} from "./types";

const MAX_FRAME_MS = 33; // Hard cap: <= 30 FPS

interface AtlasEntry {
  ax: number;
  ay: number;
  aw: number;
  ah: number;
  dx: number;
  dy: number;
  dw: number;
  dh: number;
}

interface KeyMapItem {
  key: string;
  label: string;
  polygon: number[][];
  cx: number;
  cy: number;
  ang: number;
  sx: number;
  sy: number;
  atlas: AtlasEntry;
}

interface DeskModeMap {
  homography: number[];
  atlas_w: number;
  atlas_h: number;
  mouse_uv?: number[];
  mouse: { cx: number; cy: number; ang: number; sx: number; sy: number };
  keys: Record<string, KeyMapItem>;
}

const KEYMAP = deskKeymapRaw as {
  scene_w: number;
  scene_h: number;
  sprite_scale: number;
  mouse_meta: {
    frame_w: number;
    frame_h: number;
    pivot_x: number;
    pivot_y: number;
    out_frame_w: number;
    out_frame_h: number;
  };
  tilted_variants: Record<string, DeskModeMap>;
};

const KEY_IDS = Object.keys(KEYMAP.tilted_variants["left-upright"].keys);
const ALLOWLIST_KEYS = new Set([
  "W", "A", "S", "D", "Z", "X", "C", "1", "2", "3", "4", "Shift", "Alt", "Space", "Ctrl",
]);

function getModeTag(side: KeyboardSide, labelDir: KeycapLabelDir): string {
  return `${side}-${labelDir}`;
}

function getModeMap(side: KeyboardSide, labelDir: KeycapLabelDir): DeskModeMap {
  return (
    KEYMAP.tilted_variants[getModeTag(side, labelDir)] ??
    KEYMAP.tilted_variants["left-upright"]
  );
}

function getSpritePaths(side: KeyboardSide, labelDir: KeycapLabelDir) {
  const tag = getModeTag(side, labelDir);
  const m = getModeMap(side, labelDir);
  return {
    deskSrc: `/layers/desk-tilted-${tag}.png`,
    keysSrc: `/layers/keys-pressed-tilted-${tag}.png`,
    atlasW: m.atlas_w,
    atlasH: m.atlas_h,
  };
}

function projectPtH(H: number[], u: number, v: number): { x: number; y: number } {
  const px = H[0] * u + H[1] * v + H[2];
  const py = H[3] * u + H[4] * v + H[5];
  const pw = H[6] * u + H[7] * v + H[8];
  return { x: px / pw, y: py / pw };
}

function projectFrameH(
  H: number[],
  u: number,
  v: number
): { x: number; y: number; ang: number; sx: number; sy: number } {
  const p0 = projectPtH(H, u, v);
  const px = projectPtH(H, u + 1, v);
  const py = projectPtH(H, u, v + 1);
  return {
    x: p0.x,
    y: p0.y,
    ang: (Math.atan2(px.y - p0.y, px.x - p0.x) * 180) / Math.PI,
    sx: Math.hypot(px.x - p0.x, px.y - p0.y),
    sy: Math.hypot(py.x - p0.x, py.y - p0.y),
  };
}

// Heroic larger hammer proportions matching the cream-desk mockup
const HAMMER_IMG_W = 240;
const HAMMER_IMG_H = 336;
const HAMMER_SCALE = 0.49;
const HAMMER_GRIP_X = 86;
const HAMMER_GRIP_Y = 200;
const HAMMER_STRIKE_X = 172;
const HAMMER_STRIKE_Y = 152;
const HAMMER_VX = (HAMMER_STRIKE_X - HAMMER_GRIP_X) * HAMMER_SCALE;
const HAMMER_VY = (HAMMER_STRIKE_Y - HAMMER_GRIP_Y) * HAMMER_SCALE;

function hammerGripForTarget(
  tx: number,
  ty: number,
  angleDeg: number,
  flipX: boolean
): { gx: number; gy: number } {
  const effAng = flipX ? -angleDeg : angleDeg;
  const effVx = flipX ? -HAMMER_VX : HAMMER_VX;
  const rad = (effAng * Math.PI) / 180;
  const rvx = effVx * Math.cos(rad) - HAMMER_VY * Math.sin(rad);
  const rvy = effVx * Math.sin(rad) + HAMMER_VY * Math.cos(rad);
  return { gx: tx - rvx, gy: ty - rvy };
}

function buildSparkWedgePoints(angDeg: number, rIn: number, rOut: number, hw: number): string {
  const rad = (angDeg * Math.PI) / 180;
  const ux = Math.sin(rad);
  const uy = -Math.cos(rad);
  const px = Math.cos(rad);
  const py = Math.sin(rad);
  const w0 = hw * 0.35;
  const w1 = hw;
  const pts = [
    [ux * rIn - px * w0, uy * rIn - py * w0],
    [ux * rOut - px * w1, uy * rOut - py * w1],
    [ux * rOut + px * w1, uy * rOut + py * w1],
    [ux * rIn + px * w0, uy * rIn + py * w0],
  ];
  return pts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
}

export interface KeyStateEvent {
  key: string;
  down: boolean;
}

export interface MouseStateEvent {
  button: "left" | "right" | "middle";
  down: boolean;
}

export interface MouseMoveEvent {
  nx: number;
  ny: number;
}

const COOL_HOLD_MS = 500;
const COOL_KETIBAN_MIN_MS = 700;
const COOL_SHAKE_MS = 240;
type CoolExpr = "normal" | "kaget" | "ketawa" | "ketiban";

function coolExprForKey(key: string): CoolExpr | null {
  if (key === "W" || key === "A") return "kaget";
  if (key === "S" || key === "D") return "ketawa";
  if (key === "Space") return "ketiban";
  return null;
}

const COOL_BODY_SRC: Record<CoolExpr, string> = {
  normal: "/layers/cool-normal.png",
  kaget: "/layers/cool-kaget.png",
  ketawa: "/layers/cool-ketawa.png",
  ketiban: "/layers/cool-ketiban.png",
};

/**
 * Single Cool-character tilted cream-desk Bongo stage (viewBox 600x420).
 * Backed by 3x->2x HD deterministic sprites and `desk-keymap.json` for all
 * 4 combinations: (left | right) x (upright | inverted), with mirrored tilt
 * when keyboard sits on the viewer's right.
 */
export class BongoStage {
  private container: HTMLElement;
  private sceneEl!: HTMLElement;
  private deskGroup!: HTMLElement;
  private deskImg!: HTMLImageElement;
  private deskSvg!: SVGSVGElement;
  private bodyEl!: HTMLImageElement;
  private accBackLayer!: HTMLElement;
  private accFrontLayer!: HTMLElement;
  private customBackEl!: HTMLImageElement;
  private customFrontEl!: HTMLImageElement;
  private handsSvg!: SVGSVGElement;
  private typingPawGroup!: SVGGElement;
  private typingPawUp!: SVGGElement;
  private typingPawDown!: SVGGElement;
  private typingPawShadow!: SVGEllipseElement;
  private mousePawGroup!: SVGGElement;
  private mousePawShadow!: SVGEllipseElement;
  private hammerGroup!: SVGGElement;
  private hammerFlipGroup!: SVGGElement;
  private hammerSparksGroup!: SVGGElement;
  private mouseGroup!: SVGGElement;
  private mouseCropSvg!: SVGSVGElement;
  private overlayEls = new Map<string, SVGSVGElement>();

  private rafId: number | null = null;
  private lastFrameTs = 0;
  private prevTickNow = 0;

  private heldKeys: string[] = [];
  private coolHeldExprKeys: string[] = [];
  private coolExpr: CoolExpr = "normal";
  private coolResetTimer: number | null = null;
  private coolKetibanStartAt = 0;
  private coolShakeStartAt = 0;
  private coolShakeOffset = { dx: 0, dy: 0 };
  private mouseButtons = new Set<string>();
  private mouseTargetX = 0;
  private mouseTargetY = 0;
  private mouseCurX = 0;
  private mouseCurY = 0;

  private typingPawCur = { x: 192, y: 339, rot: -2, press: 0 };
  private hammerCur = {
    gx: 58,
    gy: 206,
    rot: -16,
    sparkAlpha: 0,
    sparkX: 0,
    sparkY: 0,
  };
  private hammerTargetKey: string | null = null;
  private hammerStrikeElapsed = 0;
  private hammerStrikeTriggered = false;
  private hammerBurstActive = false;
  private rightPress = 0;
  private bodyBounce = 0;

  private tapStyle: TapStyle = "hammer";
  private keycapLabelDir: KeycapLabelDir = "upright";
  private keyboardSide: KeyboardSide = "left";
  private accHat: AccHat = "none";
  private accHeadset: AccHeadset = "none";
  private accGlasses: AccGlasses = "none";
  private accMask: AccMask = "none";
  private accWings: AccWings = "none";
  private accExtra: AccExtra = "none";
  private accCustomDataUrl = "";
  private accCustomX = 0;
  private accCustomY = 0;
  private accCustomScale = 100;
  private accCustomLayer: AccCustomLayer = "front";
  private mirrored = false;
  private speed = 1.0;
  private opacity = 100;

  constructor(container: HTMLElement) {
    this.container = container;
    this.mount();
  }

  private isHammerFlipped(): boolean {
    return this.keyboardSide === "right";
  }

  private idleHammerPose(): { gx: number; gy: number; rot: number } {
    return this.keyboardSide === "right"
      ? { gx: 542, gy: 206, rot: 16 }
      : { gx: 58, gy: 206, rot: -16 };
  }

  private restTypingPaw(): { x: number; y: number; rot: number } {
    const modeMap = getModeMap(this.keyboardSide, this.keycapLabelDir);
    const sKey = modeMap.keys.S;
    return { x: sKey.cx, y: sKey.cy - 2, rot: this.keyboardSide === "right" ? 2 : -2 };
  }

  private keyTargetScene(key: string): { x: number; y: number; rot: number; ang: number; sx: number; sy: number } {
    const modeMap = getModeMap(this.keyboardSide, this.keycapLabelDir);
    const kid = key === "Alt" ? "AltL" : key;
    const item = modeMap.keys[kid] ?? modeMap.keys.other;
    const flipX = this.isHammerFlipped();
    let rot = -2;
    if (key === "1" || key === "Shift" || key === "Ctrl") rot = -6;
    else if (key === "A" || key === "2" || key === "Z") rot = -4;
    else if (key === "D" || key === "C" || key === "Space") rot = 3;
    else if (key === "other") rot = 6;
    if (flipX) rot = -rot;
    return { x: item.cx, y: item.cy, rot, ang: item.ang, sx: item.sx, sy: item.sy };
  }

  private mount(): void {
    const paths = getSpritePaths(this.keyboardSide, this.keycapLabelDir);
    const modeMap = getModeMap(this.keyboardSide, this.keycapLabelDir);
    const mm = KEYMAP.mouse_meta;

    const overlaysHtml = KEY_IDS.map((kid) => {
      const a = modeMap.keys[kid].atlas;
      return `<svg data-ov-id="${kid}" x="${a.dx}" y="${a.dy}" width="${a.dw}" height="${a.dh}" viewBox="${a.ax} ${a.ay} ${a.aw} ${a.ah}" style="display:none;overflow:hidden"><image href="${paths.keysSrc}" width="${paths.atlasW}" height="${paths.atlasH}" /></svg>`;
    }).join("");

    const mInit = modeMap.mouse;

    this.container.innerHTML = `
      <div class="bongo-scene" data-bongo-scene>
        <div class="bongo-mirror" data-bongo-mirror>
          <!-- Layer 0: Custom PNG accessory (back) + Wings behind Cool -->
          <img class="bongo-custom-acc bongo-custom-back" data-custom-back alt="" draggable="false" style="display:none" />
          <div class="bongo-acc-layer bongo-acc-back" data-acc-back aria-hidden="true"></div>

          <!-- Layer 1: Cool character behind beveled cream desk -->
          <img class="bongo-body" src="/layers/cool-normal.png" alt="Glen Dongo" draggable="false" />

          <!-- Layer 1b: Unified 2x PNG accessories locked to Cool's head bounce/shake -->
          <div class="bongo-acc-layer bongo-acc-front" data-acc-front aria-hidden="true"></div>

          <!-- Layer 2: 3x->2x HD deterministic cream desk & compact 15-key keyboard -->
          <img class="bongo-desk-img" data-desk-img src="${paths.deskSrc}" alt="" draggable="false" />

          <!-- Layer 3: Pressed keycap atlas crops + big exposed-button mouse atlas -->
          <svg class="bongo-desk-svg" data-bongo-desk viewBox="0 0 600 420" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
            ${overlaysHtml}
            <g data-bongo-mouse transform="translate(${mInit.cx.toFixed(1)}, ${mInit.cy.toFixed(1)})">
              <svg data-mouse-crop x="${-mm.pivot_x}" y="${-mm.pivot_y}" width="${mm.frame_w}" height="${mm.frame_h}" viewBox="0 0 ${mm.out_frame_w} ${mm.out_frame_h}">
                <image href="/layers/mouse-atlas.png" width="${mm.out_frame_w * 4}" height="${mm.out_frame_h}" />
              </svg>
            </g>
          </svg>

          <!-- Layer 4: Bold dark-wristed paws + heroic hammer -->
          <svg class="bongo-hands-svg" data-hands-svg viewBox="0 0 600 420" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
            <!-- Typing paw ("Tangan" mode) -->
            <g data-typing-paw transform="translate(192, 339)">
              <ellipse data-typing-shadow cx="0" cy="17" rx="26" ry="9.5" fill="#1B1110" opacity="0.24" />
              <g data-typing-up transform="translate(0, -16) scale(1.20)">
                <path d="M-21,4 C-22,-10 -15,-22 0,-22 C15,-22 22,-10 21,4 C20,13 13,17 6,16 C2,16 -2,16 -6,16 C-13,17 -20,13 -21,4 Z"
                      fill="#FCC79A" stroke="#1B1110" stroke-width="3.6" stroke-linejoin="round" />
                <path d="M-17,6 C-14,13 -6,14 0,14 C6,14 14,13 17,6"
                      stroke="#F3B380" stroke-width="3.0" stroke-linecap="round" opacity="0.88" />
                <ellipse cx="-8" cy="-4" rx="5.5" ry="3.2" fill="#FFE0C2" opacity="0.72" transform="rotate(-18 -8 -4)" />
                <path d="M-9,11 L-9,15 M0,11.5 L0,15.5 M9,11 L9,15"
                      stroke="#1B1110" stroke-width="2.7" stroke-linecap="round" />
                <path d="M-18,-10 C-18,-23 18,-23 18,-10 L16,-2 C10,-6 -10,-6 -16,-2 Z"
                      fill="#2B2122" stroke="#1B1110" stroke-width="3.6" stroke-linejoin="round" />
                <path d="M-11,-12 C-4,-15 4,-15 11,-12" stroke="#4F4042" stroke-width="2.4" stroke-linecap="round" />
              </g>
              <g data-typing-down transform="translate(0, -1) scale(1.20)" style="display:none">
                <path d="M-23,2 C-24,-10 -15,-19 0,-19 C15,-19 24,-10 23,2 C22,10 14,13 6,12.5 C2,12.5 -2,12.5 -6,12.5 C-14,13 -22,10 -23,2 Z"
                      fill="#FCC79A" stroke="#1B1110" stroke-width="3.6" stroke-linejoin="round" />
                <path d="M-18,5 C-14,10 -6,11 0,11 C6,11 14,10 18,5"
                      stroke="#F3B380" stroke-width="3.0" stroke-linecap="round" opacity="0.88" />
                <ellipse cx="-9" cy="-4" rx="5.5" ry="2.8" fill="#FFE0C2" opacity="0.68" transform="rotate(-14 -9 -4)" />
                <path d="M-10,8 L-10,12 M0,8.5 L0,12.5 M10,8 L10,12"
                      stroke="#1B1110" stroke-width="2.7" stroke-linecap="round" />
                <path d="M-19,-8 C-19,-20 19,-20 19,-8 L17,-1 C10,-4.5 -10,-4.5 -17,-1 Z"
                      fill="#2B2122" stroke="#1B1110" stroke-width="3.6" stroke-linejoin="round" />
                <path d="M-12,-10 C-4,-13 4,-13 12,-10" stroke="#4F4042" stroke-width="2.4" stroke-linecap="round" />
              </g>
            </g>

            <!-- Mouse paw (upper palm position keeps BOTH buttons + scroll wheel 100% visible!) -->
            <g data-mouse-paw transform="translate(495, 324)">
              <ellipse data-mouse-shadow cx="0" cy="16" rx="25" ry="9" fill="#1B1110" opacity="0.22" />
              <g transform="scale(1.08)">
                <path d="M-21,2 C-22,-13 -13,-23 1,-23 C15,-23 23,-12 22,3 C21,12 13,16 5,15 C0,15 -5,15 -10,15 C-16,15 -20,10 -21,2 Z"
                      fill="#FCC79A" stroke="#1B1110" stroke-width="3.8" stroke-linejoin="round" />
                <path d="M-16,6 C-12,12 -4,13 3,13 C10,13 15,11 18,6"
                      stroke="#F3B380" stroke-width="3.0" stroke-linecap="round" opacity="0.88" />
                <ellipse cx="-7" cy="-5" rx="5.5" ry="3.2" fill="#FFE0C2" opacity="0.72" transform="rotate(-18 -7 -5)" />
                <path d="M-8,10.5 L-8,14.5 M2,10.5 L2,14.5 M11,9.5 L11,13.5"
                      stroke="#1B1110" stroke-width="2.7" stroke-linecap="round" />
                <path d="M-17,-10 C-17,-23 18,-23 18,-10 L16,-2 C10,-6 -9,-6 -16,-2 Z"
                      fill="#2B2122" stroke="#1B1110" stroke-width="3.8" stroke-linejoin="round" />
                <path d="M-10,-12 C-3,-15 5,-15 12,-12" stroke="#4F4042" stroke-width="2.4" stroke-linecap="round" />
              </g>
            </g>

            <!-- Heroic Keyboard Hammer + Holding Paw ("Palu" mode) -->
            <g data-hammer-group transform="translate(58, 206) rotate(-16)">
              <g data-hammer-flip>
                <ellipse cx="2" cy="18" rx="24" ry="8.5" fill="#1B1110" opacity="0.20" />
                <g transform="scale(1.30)">
                  <ellipse cx="-6" cy="-1" rx="15.5" ry="12.5" fill="#FCC79A" stroke="#1B1110" stroke-width="3.4" />
                </g>
                <image href="/layers/hammer.png"
                       x="${(-HAMMER_GRIP_X * HAMMER_SCALE).toFixed(2)}"
                       y="${(-HAMMER_GRIP_Y * HAMMER_SCALE).toFixed(2)}"
                       width="${(HAMMER_IMG_W * HAMMER_SCALE).toFixed(2)}"
                       height="${(HAMMER_IMG_H * HAMMER_SCALE).toFixed(2)}"
                       preserveAspectRatio="none" />
                <g transform="scale(1.30)">
                  <rect x="-5.5" y="-10" width="18.5" height="19" rx="7" fill="#FCC79A" stroke="#1B1110" stroke-width="3.4" />
                  <path d="M1,-3.5 L10,-3.5 M1,3 L10,3" stroke="#1B1110" stroke-width="2.4" stroke-linecap="round" />
                  <rect x="-18" y="3" width="22" height="13.5" rx="6" fill="#2B2122" stroke="#1B1110" stroke-width="3.4" />
                  <path d="M-12,7 L-2,7" stroke="#4F4042" stroke-width="2.2" stroke-linecap="round" />
                </g>
              </g>
            </g>

            <!-- Bold brown impact sparks -->
            <g data-hammer-sparks style="display:none">
              <polygon points="${buildSparkWedgePoints(62, 26, 42, 6.8)}" fill="#5E3A2A" />
              <polygon points="${buildSparkWedgePoints(92, 26, 44, 7.6)}" fill="#5E3A2A" />
              <polygon points="${buildSparkWedgePoints(122, 26, 40, 6.4)}" fill="#5E3A2A" />
            </g>
          </svg>

          <!-- Layer 5: Custom PNG accessory (front) -->
          <img class="bongo-custom-acc bongo-custom-front" data-custom-front alt="" draggable="false" style="display:none" />
        </div>
      </div>
    `;

    this.sceneEl = this.container.querySelector("[data-bongo-scene]") as HTMLElement;
    this.deskGroup = this.container.querySelector("[data-bongo-mirror]") as HTMLElement;
    this.deskImg = this.container.querySelector("[data-desk-img]") as HTMLImageElement;
    this.deskSvg = this.container.querySelector("[data-bongo-desk]") as SVGSVGElement;
    this.bodyEl = this.container.querySelector(".bongo-body") as HTMLImageElement;
    this.accBackLayer = this.container.querySelector("[data-acc-back]") as HTMLElement;
    this.accFrontLayer = this.container.querySelector("[data-acc-front]") as HTMLElement;
    this.customBackEl = this.container.querySelector("[data-custom-back]") as HTMLImageElement;
    this.customFrontEl = this.container.querySelector("[data-custom-front]") as HTMLImageElement;
    this.handsSvg = this.container.querySelector("[data-hands-svg]") as SVGSVGElement;
    this.typingPawGroup = this.container.querySelector("[data-typing-paw]") as SVGGElement;
    this.typingPawUp = this.container.querySelector("[data-typing-up]") as SVGGElement;
    this.typingPawDown = this.container.querySelector("[data-typing-down]") as SVGGElement;
    this.typingPawShadow = this.container.querySelector("[data-typing-shadow]") as SVGEllipseElement;
    this.mousePawGroup = this.container.querySelector("[data-mouse-paw]") as SVGGElement;
    this.mousePawShadow = this.container.querySelector("[data-mouse-shadow]") as SVGEllipseElement;
    this.hammerGroup = this.container.querySelector("[data-hammer-group]") as SVGGElement;
    this.hammerFlipGroup = this.container.querySelector("[data-hammer-flip]") as SVGGElement;
    this.hammerSparksGroup = this.container.querySelector("[data-hammer-sparks]") as SVGGElement;
    this.mouseGroup = this.deskSvg.querySelector("[data-bongo-mouse]") as SVGGElement;
    this.mouseCropSvg = this.deskSvg.querySelector("[data-mouse-crop]") as SVGSVGElement;

    this.overlayEls.clear();
    this.deskSvg.querySelectorAll<SVGSVGElement>("[data-ov-id]").forEach((el) => {
      const id = el.dataset.ovId;
      if (id) this.overlayEls.set(id, el);
    });

    const idle = this.idleHammerPose();
    this.hammerCur.gx = idle.gx;
    this.hammerCur.gy = idle.gy;
    this.hammerCur.rot = idle.rot;
    this.typingPawCur = { ...this.restTypingPaw(), press: 0 };
    this.applyStatic();
  }

  private syncDeskSprites(): void {
    const paths = getSpritePaths(this.keyboardSide, this.keycapLabelDir);
    const modeMap = getModeMap(this.keyboardSide, this.keycapLabelDir);
    if (this.deskImg.getAttribute("src") !== paths.deskSrc) {
      this.deskImg.setAttribute("src", paths.deskSrc);
    }
    this.overlayEls.forEach((svgEl, kid) => {
      const a = modeMap.keys[kid].atlas;
      svgEl.setAttribute("x", `${a.dx}`);
      svgEl.setAttribute("y", `${a.dy}`);
      svgEl.setAttribute("width", `${a.dw}`);
      svgEl.setAttribute("height", `${a.dh}`);
      svgEl.setAttribute("viewBox", `${a.ax} ${a.ay} ${a.aw} ${a.ah}`);
      const img = svgEl.querySelector("image");
      if (img) {
        img.setAttribute("href", paths.keysSrc);
        img.setAttribute("width", `${paths.atlasW}`);
        img.setAttribute("height", `${paths.atlasH}`);
      }
    });
  }

  public configure(opts: {
    tapStyle?: TapStyle;
    keycapLabelDir?: KeycapLabelDir;
    keyboardSide?: KeyboardSide;
    accHat?: AccHat;
    accHeadset?: AccHeadset;
    accGlasses?: AccGlasses;
    accMask?: AccMask;
    accWings?: AccWings;
    accExtra?: AccExtra;
    accCustomDataUrl?: string;
    accCustomX?: number;
    accCustomY?: number;
    accCustomScale?: number;
    accCustomLayer?: AccCustomLayer;
    mirrored: boolean;
    speed: number;
    opacity: number;
  }): void {
    const nextTapStyle: TapStyle = opts.tapStyle === "hand" ? "hand" : "hammer";
    const nextDir: KeycapLabelDir = opts.keycapLabelDir === "inverted" ? "inverted" : "upright";
    const nextSide: KeyboardSide = opts.keyboardSide === "right" ? "right" : "left";

    const tapChanged = this.tapStyle !== nextTapStyle;
    const modeChanged =
      getModeTag(this.keyboardSide, this.keycapLabelDir) !== getModeTag(nextSide, nextDir);

    this.tapStyle = nextTapStyle;
    this.keycapLabelDir = nextDir;
    this.keyboardSide = nextSide;
    this.accHat = opts.accHat ?? "none";
    this.accHeadset = opts.accHeadset ?? "none";
    this.accGlasses = opts.accGlasses ?? "none";
    this.accMask = opts.accMask ?? "none";
    this.accWings = opts.accWings ?? "none";
    this.accExtra = opts.accExtra ?? "none";
    this.accCustomDataUrl = opts.accCustomDataUrl ?? "";
    this.accCustomX = Math.max(-200, Math.min(200, opts.accCustomX ?? 0));
    this.accCustomY = Math.max(-200, Math.min(200, opts.accCustomY ?? 0));
    this.accCustomScale = Math.max(20, Math.min(200, opts.accCustomScale ?? 100));
    this.accCustomLayer = opts.accCustomLayer === "back" ? "back" : "front";
    this.mirrored = opts.mirrored;
    this.speed = Math.max(0.4, Math.min(2.2, opts.speed));
    this.opacity = Math.max(25, Math.min(100, opts.opacity));

    this.renderAccessories();
    this.syncCustomAccessory();

    if (modeChanged) {
      this.syncDeskSprites();
      this.typingPawCur = { ...this.restTypingPaw(), press: 0 };
    }
    if (tapChanged || modeChanged) {
      const idle = this.idleHammerPose();
      this.hammerTargetKey = null;
      this.hammerBurstActive = false;
      this.hammerStrikeTriggered = false;
      this.hammerStrikeElapsed = 0;
      this.hammerCur = {
        gx: idle.gx,
        gy: idle.gy,
        rot: idle.rot,
        sparkAlpha: 0,
        sparkX: 0,
        sparkY: 0,
      };
    }

    this.updateBodySrc();
    this.syncHandLayerVisibility();
    this.sceneEl.style.opacity = `${this.opacity / 100}`;
    this.sceneEl.classList.toggle("mirrored", this.mirrored);
    this.deskGroup.style.transform = this.mirrored ? "scaleX(-1)" : "scaleX(1)";
    this.applyStatic();
  }

  private usesCoolKetiban(): boolean {
    return this.coolExpr === "ketiban";
  }

  private activeUsesHammer(): boolean {
    return this.tapStyle === "hammer" && !this.usesCoolKetiban();
  }

  private syncHandLayerVisibility(): void {
    const usesHammer = this.activeUsesHammer();
    this.handsSvg.style.display = "block";
    this.typingPawGroup.style.display = !usesHammer ? "inline" : "none";
    this.mousePawGroup.style.display = "inline";
    this.hammerGroup.style.display = usesHammer ? "inline" : "none";
    this.hammerFlipGroup.setAttribute("transform", this.isHammerFlipped() ? "scale(-1, 1)" : "");
    if (!usesHammer) {
      this.hammerSparksGroup.style.display = "none";
    }
  }

  private clearCoolTimer(): void {
    if (this.coolResetTimer !== null) {
      window.clearTimeout(this.coolResetTimer);
      this.coolResetTimer = null;
    }
  }

  private syncCustomAccessory(): void {
    const has = this.accCustomDataUrl.length > 0;
    const isBack = this.accCustomLayer === "back";
    const apply = (el: HTMLImageElement, show: boolean) => {
      if (!show) {
        el.style.display = "none";
        return;
      }
      if (el.getAttribute("src") !== this.accCustomDataUrl) {
        el.setAttribute("src", this.accCustomDataUrl);
      }
      el.style.display = "block";
      const pctX = (300 + this.accCustomX) / 6;
      const pctY = (110 + this.accCustomY) / 4.2;
      const pctW = (140 * this.accCustomScale) / 100 / 6;
      el.style.left = `${pctX.toFixed(2)}%`;
      el.style.top = `${pctY.toFixed(2)}%`;
      el.style.width = `${pctW.toFixed(2)}%`;
    };
    apply(this.customBackEl, has && isBack);
    apply(this.customFrontEl, has && !isBack);
  }

  private renderAccessories(): void {
    const imgTag = (slot: "hat" | "headset" | "glasses" | "mask" | "wings" | "extra", id: string) => {
      const it = getAccItem(slot, id);
      if (!it) return "";
      return `<img class="bongo-acc-item" data-acc-slot="${slot}" src="/accessories/${it.file}" alt="" draggable="false" style="${accSceneImgStyle(it)}" />`;
    };
    this.accBackLayer.innerHTML = imgTag("wings", this.accWings);
    this.accFrontLayer.innerHTML = [
      imgTag("mask", this.accMask),
      imgTag("glasses", this.accGlasses),
      imgTag("headset", this.accHeadset),
      imgTag("hat", this.accHat),
      imgTag("extra", this.accExtra),
    ].join("");
    this.syncKetibanAccVisibility();
  }

  private syncKetibanAccVisibility(): void {
    const bonked = this.coolExpr === "ketiban";
    const hatEl = this.accFrontLayer.querySelector<HTMLElement>('[data-acc-slot="hat"]');
    if (hatEl) hatEl.style.display = bonked ? "none" : "block";
    const extraEl = this.accFrontLayer.querySelector<HTMLElement>('[data-acc-slot="extra"]');
    if (extraEl) {
      extraEl.style.display = bonked && this.accExtra === "devil_horns" ? "none" : "block";
    }
  }

  private updateBodySrc(): void {
    const bodySrc = COOL_BODY_SRC[this.coolExpr];
    if (this.bodyEl.getAttribute("src") !== bodySrc) {
      this.bodyEl.setAttribute("src", bodySrc);
    }
    this.syncKetibanAccVisibility();
  }

  private updateCoolExpression(key: string, down: boolean): void {
    const expr = coolExprForKey(key);
    if (!expr) return;
    const now = performance.now();

    if (down) {
      this.clearCoolTimer();
      this.coolHeldExprKeys = this.coolHeldExprKeys.filter((k) => k !== key);
      this.coolHeldExprKeys.push(key);
      this.coolExpr = expr;
      if (expr === "ketiban") {
        this.coolKetibanStartAt = now;
        this.coolShakeStartAt = now;
        this.hammerTargetKey = null;
        this.hammerBurstActive = false;
        this.hammerStrikeTriggered = false;
        this.hammerCur.sparkAlpha = 0;
        this.bodyBounce = Math.max(this.bodyBounce, 1.0);
        this.ensureLoop();
      } else {
        this.coolShakeStartAt = 0;
        this.coolShakeOffset = { dx: 0, dy: 0 };
      }
    } else {
      this.coolHeldExprKeys = this.coolHeldExprKeys.filter((k) => k !== key);
      if (this.coolHeldExprKeys.length > 0) {
        const lastKey = this.coolHeldExprKeys[this.coolHeldExprKeys.length - 1];
        this.coolExpr = coolExprForKey(lastKey) ?? "normal";
        this.clearCoolTimer();
      } else if (this.coolExpr !== "normal") {
        this.clearCoolTimer();
        let delay = COOL_HOLD_MS;
        if (this.coolExpr === "ketiban" && this.coolKetibanStartAt > 0) {
          const minRem = Math.max(0, COOL_KETIBAN_MIN_MS - (now - this.coolKetibanStartAt));
          delay = Math.max(COOL_HOLD_MS, minRem);
        }
        this.coolResetTimer = window.setTimeout(() => {
          this.coolResetTimer = null;
          if (this.coolHeldExprKeys.length === 0) {
            this.coolExpr = "normal";
            this.coolKetibanStartAt = 0;
            this.coolShakeStartAt = 0;
            this.coolShakeOffset = { dx: 0, dy: 0 };
            this.updateBodySrc();
            this.syncHandLayerVisibility();
            this.applyStatic();
          }
        }, delay);
      }
    }
    this.updateBodySrc();
    this.syncHandLayerVisibility();
  }

  public onKeyState(ev: KeyStateEvent): void {
    const key = ALLOWLIST_KEYS.has(ev.key) ? ev.key : "other";
    if (ev.down) {
      this.heldKeys = this.heldKeys.filter((k) => k !== key);
      this.heldKeys.push(key);
    } else {
      this.heldKeys = this.heldKeys.filter((k) => k !== key);
    }
    this.updateCoolExpression(key, ev.down);
    if (ev.down) {
      if (this.activeUsesHammer()) {
        this.hammerTargetKey = key;
        this.hammerStrikeElapsed = 0;
        this.hammerStrikeTriggered = false;
        this.hammerBurstActive = true;
        this.bodyBounce = Math.max(this.bodyBounce, 0.35);
      } else {
        this.bodyBounce = Math.max(this.bodyBounce, 1.0);
      }
    }
    this.updateKeyHighlights();
    this.ensureLoop();
  }

  public onMouseState(ev: MouseStateEvent): void {
    if (ev.down) {
      this.mouseButtons.add(ev.button);
      this.bodyBounce = Math.max(this.bodyBounce, 0.7);
    } else {
      this.mouseButtons.delete(ev.button);
    }
    const mm = KEYMAP.mouse_meta;
    const frameIdx =
      (this.mouseButtons.has("left") ? 1 : 0) | (this.mouseButtons.has("right") ? 2 : 0);
    this.mouseCropSvg.setAttribute(
      "viewBox",
      `${frameIdx * mm.out_frame_w} 0 ${mm.out_frame_w} ${mm.out_frame_h}`
    );
    this.ensureLoop();
  }

  public onMouseMove(ev: MouseMoveEvent): void {
    const sx = this.mirrored ? -1 : 1;
    this.mouseTargetX = Math.max(-1, Math.min(1, ev.nx)) * 15 * sx;
    this.mouseTargetY = Math.max(-1, Math.min(1, ev.ny)) * 7;
    this.ensureLoop();
  }

  public dispose(): void {
    this.clearCoolTimer();
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
  }

  private updateKeyHighlights(): void {
    const heldSet = new Set(this.heldKeys);
    this.overlayEls.forEach((svgEl, kid) => {
      const kname = KEYMAP.tilted_variants["left-upright"].keys[kid].key;
      svgEl.style.display = heldSet.has(kname) ? "inline" : "none";
    });
  }

  private ensureLoop(): void {
    if (this.rafId !== null) return;
    this.lastFrameTs = 0;
    this.prevTickNow = 0;
    this.rafId = requestAnimationFrame(this.tick);
  }

  private applyStatic(): void {
    const lDown = this.typingPawCur.press > 0.35;
    const usesHammer = this.activeUsesHammer();
    const modeMap = getModeMap(this.keyboardSide, this.keycapLabelDir);
    const H = modeMap.homography;

    if (usesHammer) {
      this.hammerGroup.setAttribute(
        "transform",
        `translate(${this.hammerCur.gx.toFixed(1)}, ${this.hammerCur.gy.toFixed(1)}) rotate(${this.hammerCur.rot.toFixed(2)})`
      );
      if (this.hammerCur.sparkAlpha > 0.02) {
        this.hammerSparksGroup.style.display = "inline";
        this.hammerSparksGroup.setAttribute(
          "transform",
          `translate(${this.hammerCur.sparkX.toFixed(1)}, ${this.hammerCur.sparkY.toFixed(1)})`
        );
        this.hammerSparksGroup.setAttribute("opacity", this.hammerCur.sparkAlpha.toFixed(2));
      } else {
        this.hammerSparksGroup.style.display = "none";
      }
    }

    if (!usesHammer) {
      this.typingPawGroup.setAttribute(
        "transform",
        `translate(${this.typingPawCur.x.toFixed(1)}, ${this.typingPawCur.y.toFixed(1)}) rotate(${this.typingPawCur.rot.toFixed(2)})`
      );
      this.typingPawUp.style.display = lDown ? "none" : "inline";
      this.typingPawDown.style.display = lDown ? "inline" : "none";
      const lShadowScale = lDown ? 0.92 : 1.08;
      this.typingPawShadow.setAttribute(
        "transform",
        `translate(0, ${lDown ? -2 : 0}) scale(${lShadowScale.toFixed(2)})`
      );
      this.typingPawShadow.setAttribute("opacity", lDown ? "0.14" : "0.24");
    }

    const baseMouse = modeMap.mouse_uv ?? [495, 349];
    const mf = projectFrameH(H, baseMouse[0] + this.mouseCurX, baseMouse[1] + this.mouseCurY);
    this.mouseGroup.setAttribute(
      "transform",
      `translate(${mf.x.toFixed(1)}, ${mf.y.toFixed(1)}) rotate(${mf.ang.toFixed(2)}) scale(${mf.sx.toFixed(3)}, ${mf.sy.toFixed(3)})`
    );

    // Mouse paw rests on upper palm end so BOTH mouse buttons + scroll wheel stay uncovered!
    const rf = projectFrameH(H, baseMouse[0] + this.mouseCurX, baseMouse[1] - 25 + this.mouseCurY);
    const ry = rf.y + this.rightPress * 6 * rf.sy;
    const rRot = this.rightPress * -4 + this.mouseCurX * 0.22;
    this.mousePawGroup.setAttribute(
      "transform",
      `translate(${rf.x.toFixed(1)}, ${ry.toFixed(1)}) rotate(${(rf.ang + rRot).toFixed(2)}) scale(${(rf.sx * (1 + this.rightPress * 0.03)).toFixed(3)}, ${(rf.sy * (1 - this.rightPress * 0.06)).toFixed(3)})`
    );
    this.mousePawShadow.setAttribute("opacity", (0.24 - this.rightPress * 0.1).toFixed(2));

    const sx = this.coolShakeOffset.dx;
    const sy = this.coolShakeOffset.dy - this.bodyBounce * 3.0;
    const tfStr = `translate3d(${sx.toFixed(1)}px, ${sy.toFixed(1)}px, 0)`;
    this.bodyEl.style.transform = tfStr;
    this.accBackLayer.style.transform = tfStr;
    this.accFrontLayer.style.transform = tfStr;
    this.customBackEl.style.transform = `translate(-50%, -50%) ${tfStr}`;
    this.customFrontEl.style.transform = `translate(-50%, -50%) ${tfStr}`;
  }

  private tick = (now: number): void => {
    if (this.lastFrameTs !== 0 && now - this.lastFrameTs < MAX_FRAME_MS) {
      this.rafId = requestAnimationFrame(this.tick);
      return;
    }
    const dtMs = this.prevTickNow === 0 ? MAX_FRAME_MS : Math.min(80, Math.max(8, now - this.prevTickNow));
    this.lastFrameTs = now;
    this.prevTickNow = now;

    const usesHammer = this.activeUsesHammer();
    const flipX = this.isHammerFlipped();
    const idle = this.idleHammerPose();
    const restPaw = this.restTypingPaw();
    const activeKey = this.heldKeys[this.heldKeys.length - 1];
    const pawTarget = activeKey ? this.keyTargetScene(activeKey) : restPaw;
    const isPressed = activeKey ? 1 : 0;

    const kMove = Math.min(1, 0.50 * this.speed);
    const kPress = Math.min(1, (isPressed ? 0.78 : 0.34) * this.speed);
    const kMouse = Math.min(1, 0.40 * this.speed);
    const kRightPress = Math.min(1, (this.mouseButtons.size > 0 ? 0.78 : 0.34) * this.speed);

    this.typingPawCur.x += (pawTarget.x - this.typingPawCur.x) * kMove;
    this.typingPawCur.y += (pawTarget.y - this.typingPawCur.y) * kMove;
    this.typingPawCur.rot += (pawTarget.rot - this.typingPawCur.rot) * kMove;
    this.typingPawCur.press += (isPressed - this.typingPawCur.press) * kPress;

    if (usesHammer) {
      this.hammerStrikeElapsed += dtMs * this.speed;
      if (this.hammerBurstActive && this.hammerStrikeElapsed >= 130 && this.heldKeys.length === 0) {
        this.hammerBurstActive = false;
      }

      let strikeKey: string | null = null;
      if (this.hammerBurstActive && this.hammerStrikeElapsed < 130) {
        strikeKey = this.hammerTargetKey;
      } else if (activeKey) {
        strikeKey = activeKey;
        if (this.hammerTargetKey !== activeKey) {
          this.hammerTargetKey = activeKey;
          this.hammerStrikeElapsed = 165;
        }
      } else {
        this.hammerTargetKey = null;
      }

      this.hammerCur.sparkAlpha = Math.max(0, this.hammerCur.sparkAlpha - (dtMs / 170) * this.speed);

      let goalGx = idle.gx;
      let goalGy = idle.gy;
      let goalRot = idle.rot;
      let hMoveAlpha = Math.min(1, 0.34 * this.speed);
      let hRotAlpha = Math.min(1, 0.38 * this.speed);

      if (strikeKey) {
        const tgt = this.keyTargetScene(strikeKey);
        const tx = tgt.x;
        const ty = tgt.y - 2;
        const e = this.hammerStrikeElapsed;
        if (e < 30) {
          goalRot = flipX ? 22 : -22;
          const gp = hammerGripForTarget(tx, ty - 10, -22, flipX);
          goalGx = gp.gx;
          goalGy = gp.gy;
          hMoveAlpha = Math.min(1, 0.72 * this.speed);
          hRotAlpha = Math.min(1, 0.80 * this.speed);
        } else if (e < 92) {
          goalRot = flipX ? -26 : 26;
          const gp = hammerGripForTarget(tx, ty + 1, 26, flipX);
          goalGx = gp.gx;
          goalGy = gp.gy;
          hMoveAlpha = Math.min(1, 0.90 * this.speed);
          hRotAlpha = Math.min(1, 0.92 * this.speed);
          if (!this.hammerStrikeTriggered) {
            this.hammerStrikeTriggered = true;
            this.hammerCur.sparkAlpha = 1.0;
            this.hammerCur.sparkX = tx;
            this.hammerCur.sparkY = ty;
            this.bodyBounce = Math.max(this.bodyBounce, 1.0);
          }
        } else if (e < 160) {
          goalRot = flipX ? -14 : 14;
          const gp = hammerGripForTarget(tx, ty - 5, 14, flipX);
          goalGx = gp.gx;
          goalGy = gp.gy;
          hMoveAlpha = Math.min(1, 0.75 * this.speed);
          hRotAlpha = Math.min(1, 0.78 * this.speed);
        } else {
          goalRot = flipX ? -22 : 22;
          const gp = hammerGripForTarget(tx, ty, 22, flipX);
          goalGx = gp.gx;
          goalGy = gp.gy;
          hMoveAlpha = Math.min(1, 0.65 * this.speed);
          hRotAlpha = Math.min(1, 0.70 * this.speed);
        }
      }

      this.hammerCur.gx += (goalGx - this.hammerCur.gx) * hMoveAlpha;
      this.hammerCur.gy += (goalGy - this.hammerCur.gy) * hMoveAlpha;
      this.hammerCur.rot += (goalRot - this.hammerCur.rot) * hRotAlpha;
    }

    let shaking = false;
    if (this.usesCoolKetiban() && this.coolShakeStartAt > 0) {
      const age = now - this.coolShakeStartAt;
      if (age >= 0 && age < COOL_SHAKE_MS) {
        const decay = 1 - age / COOL_SHAKE_MS;
        const c = Math.cos(age * 0.09);
        this.coolShakeOffset = {
          dx: c * 4.5 * decay,
          dy: Math.abs(c) * 1.8 * decay,
        };
        shaking = true;
      } else {
        this.coolShakeStartAt = 0;
        this.coolShakeOffset = { dx: 0, dy: 0 };
      }
    } else {
      this.coolShakeStartAt = 0;
      this.coolShakeOffset = { dx: 0, dy: 0 };
    }

    this.mouseCurX += (this.mouseTargetX - this.mouseCurX) * kMouse;
    this.mouseCurY += (this.mouseTargetY - this.mouseCurY) * kMouse;
    this.rightPress += ((this.mouseButtons.size > 0 ? 1 : 0) - this.rightPress) * kRightPress;
    this.bodyBounce *= 0.72;

    this.applyStatic();

    const hammerSettled =
      !usesHammer ||
      (!this.hammerBurstActive &&
        this.heldKeys.length === 0 &&
        Math.abs(this.hammerCur.gx - idle.gx) < 0.25 &&
        Math.abs(this.hammerCur.gy - idle.gy) < 0.25 &&
        Math.abs(this.hammerCur.rot - idle.rot) < 0.25 &&
        this.hammerCur.sparkAlpha < 0.02);

    const settled =
      !shaking &&
      this.heldKeys.length === 0 &&
      this.mouseButtons.size === 0 &&
      hammerSettled &&
      Math.abs(this.typingPawCur.x - restPaw.x) < 0.25 &&
      Math.abs(this.typingPawCur.y - restPaw.y) < 0.25 &&
      Math.abs(this.typingPawCur.rot - restPaw.rot) < 0.25 &&
      Math.abs(this.typingPawCur.press) < 0.02 &&
      Math.abs(this.mouseTargetX - this.mouseCurX) < 0.2 &&
      Math.abs(this.mouseTargetY - this.mouseCurY) < 0.2 &&
      Math.abs(this.rightPress) < 0.02 &&
      this.bodyBounce < 0.02;

    if (settled) {
      this.typingPawCur = { ...restPaw, press: 0 };
      this.hammerCur = {
        gx: idle.gx,
        gy: idle.gy,
        rot: idle.rot,
        sparkAlpha: 0,
        sparkX: 0,
        sparkY: 0,
      };
      this.mouseCurX = this.mouseTargetX;
      this.mouseCurY = this.mouseTargetY;
      this.rightPress = 0;
      this.bodyBounce = 0;
      this.prevTickNow = 0;
      this.applyStatic();
      this.rafId = null;
      return;
    }

    this.rafId = requestAnimationFrame(this.tick);
  };
}
