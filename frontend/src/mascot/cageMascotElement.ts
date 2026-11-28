import type { MascotMode } from '../types';

export interface MascotCfg {
  theme: string;
  size: number;
  speed: number;
  energy: number;
  follow: boolean;
  auto: boolean;
  transparent: boolean;
  caption: boolean;
  gravity: number;
  faceStyle: 'terminal' | 'eyes' | 'dots';
  barCount: number;
  cage: 'round' | 'hex' | 'square';
  head: 'cloud' | 'round' | 'square';
  glow: number;
  texture: boolean;
  paused?: boolean;
  reducedMotion?: boolean;
  lang?: 'ru' | 'en';
  bg: string;
  ink: string;
  shell: string;
  shade: string;
  face: string;
  eye: string;
  metal: string;
  accent: string;
}

const THEMES: Record<string, Partial<MascotCfg>> = {
  blacksite: { bg: '#080808', ink: '#f1f1ef', shell: '#d8d8d5', shade: '#777777', face: '#111111', eye: '#ffffff', metal: '#d6d6d6', accent: '#ffffff', glow: 0, texture: true, cage: 'round', head: 'cloud' },
  neon: { bg: '#080b16', ink: '#e9faff', shell: '#6c94ff', shade: '#343caa', face: '#101b37', eye: '#74faff', metal: '#6cecff', accent: '#f54fe4', glow: 70, texture: false, cage: 'hex', head: 'cloud' },
  pure: { bg: '#fafafa', ink: '#141414', shell: '#ffffff', shade: '#d5d9d8', face: '#151817', eye: '#a5ffad', metal: '#303632', accent: '#32c759', glow: 0, texture: false, cage: 'round', head: 'cloud' },
  xp: { bg: '#e9e9dc', ink: '#173b75', shell: '#7299f5', shade: '#354eac', face: '#162e56', eye: '#c1ffff', metal: '#74849f', accent: '#2180f2', glow: 0, texture: false, cage: 'square', head: 'cloud' },
  terminal: { bg: '#061008', ink: '#a7f5a1', shell: '#1e4625', shade: '#102916', face: '#06130a', eye: '#a7ff91', metal: '#6ad86e', accent: '#91f785', glow: 25, texture: true, cage: 'square', head: 'square' },
};

const DEFAULTS: MascotCfg = {
  theme: 'neon',
  size: 100,
  speed: 100,
  energy: 65,
  follow: true,
  auto: true,
  transparent: true,
  caption: true,
  gravity: 100,
  faceStyle: 'terminal',
  barCount: 6,
  cage: 'hex',
  head: 'cloud',
  glow: 70,
  texture: false,
  paused: false,
  reducedMotion: false,
  bg: '#080b16',
  ink: '#e9faff',
  shell: '#6c94ff',
  shade: '#343caa',
  face: '#101b37',
  eye: '#74faff',
  metal: '#6cecff',
  accent: '#f54fe4',
};

const SHAPES: Record<string, { back: string; top: string; front: string; base: string }> = {
  round: {
    back: 'M76 258 V109 Q76 42 160 32 Q244 42 244 109 V258',
    top: 'M76 109 Q160 126 244 109',
    front: 'M76 258 Q160 285 244 258',
    base: 'M76 258 Q160 286 244 258 L244 269 Q160 298 76 269Z',
  },
  hex: {
    back: 'M66 258 V96 L111 51 L209 51 L254 96 V258',
    top: 'M66 96 L111 110 L209 110 L254 96',
    front: 'M66 258 L111 276 H209 L254 258',
    base: 'M66 258 L111 276 H209 L254 258 V270 L209 288 H111 L66 270Z',
  },
  square: {
    back: 'M67 258 V57 H253 V258',
    top: 'M67 57 H253',
    front: 'M67 258 H253',
    base: 'M67 258 H253 V275 H67Z',
  },
};

const clamp = (x: number, a: number, b: number) => Math.max(a, Math.min(b, x));
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

export class CageMascotElement extends HTMLElement {
  cfg: MascotCfg = { ...DEFAULTS };
  mode: MascotMode = 'idle';
  private ready = false;
  private t = 0;
  private start = 0;
  private x = 0;
  private y = 0;
  private lookX = 0;
  private lookY = 0;
  private next = 5;
  private pointer: { clientX: number; clientY: number } | null = null;
  private drag: { id: number; sx: number; sy: number; x: number; y: number; moved: boolean } | null = null;
  private last = 0;
  private blinkAt = 2;
  private frame = 0;
  private autoSleep = false;

  private svg!: SVGSVGElement;
  private stage!: HTMLElement;
  private robot!: SVGGElement;

  static get observedAttributes() {
    return ['theme', 'state', 'transparent'];
  }

  constructor() {
    super();
    this.attachShadow({ mode: 'open' });
  }

  private q(sel: string): HTMLElement {
    return this.shadowRoot!.querySelector(sel) as HTMLElement;
  }

  private onMove = (e: PointerEvent) => {
    this.pointer = { clientX: e.clientX, clientY: e.clientY };
    if (this.drag && e.pointerId === this.drag.id) {
      const p = this.point(e);
      this.drag.x = clamp(p.x - 160, -37, 37);
      this.drag.y = clamp(p.y - 165, -78, 0);
      if (Math.abs(e.clientX - this.drag.sx) + Math.abs(e.clientY - this.drag.sy) > 7) {
        this.drag.moved = true;
      }
    }
  };

  private onUp = (e: PointerEvent) => {
    if (!this.drag || e.pointerId !== this.drag.id) return;
    const d = this.drag;
    this.drag = null;
    if (d.moved) {
      this.play('happy');
    } else {
      this.play(this.mode === 'sleep' ? 'happy' : 'jump');
    }
  };

  private onBlur = () => {
    this.pointer = null;
    this.drag = null;
  };

  connectedCallback() {
    if (this.ready) return;
    this.ready = true;
    this.shadowRoot!.innerHTML = `<style>
      :host{display:block;width:100%;height:100%;min-height:140px;contain:layout paint;--bg:#080808;--ink:#fff;--shell:#ddd;--shade:#777;--face:#111;--eye:#fff;--metal:#ddd;--accent:#fff;--glow:0px;user-select:none;-webkit-user-select:none;touch-action:none}
      .stage{height:100%;width:100%;display:grid;place-items:center;position:relative;overflow:hidden;background:var(--bg);color:var(--ink)}
      .stage.clear{background:transparent}
      .stage svg{position:absolute;inset:0;width:100%;height:100%;max-width:100%;max-height:100%;overflow:visible;display:block}
      .ink{stroke:var(--ink)}.metal{stroke:var(--metal)}.shell{fill:var(--shell);stroke:var(--ink)}.shade{fill:var(--shade);stroke:var(--ink)}.accent{stroke:var(--accent)}.screen{fill:var(--face);stroke:var(--ink)}.eye{stroke:var(--eye);fill:none;stroke-linecap:round;stroke-linejoin:round}
      .robot{cursor:grab;outline:none}.robot:active{cursor:grabbing}
      .glow{filter:drop-shadow(0 0 var(--glow) var(--accent))}
      .cage-hit{cursor:pointer;pointer-events:stroke}.bar{pointer-events:none}
      .label{position:absolute;bottom:3%;left:0;right:0;text-align:center;font:10px/1.3 ui-monospace,monospace;letter-spacing:.16em;color:var(--ink);opacity:.72;pointer-events:none}
      .hint{position:absolute;top:6%;right:6%;font:9px ui-monospace,monospace;letter-spacing:.1em;opacity:.5}
      .stage[data-theme=xp] svg{shape-rendering:crispEdges}
      .stage[data-theme=pure] .glow{filter:none}
      .stage[data-theme=blacksite] .label{font-weight:bold}
      .stage[data-theme=xp] .label{font-family:Tahoma,sans-serif;letter-spacing:.03em}
    </style>
    <div class="stage clear" part="stage">
      <svg viewBox="0 0 320 340" role="img" aria-label="Codex Mascot in Cage">
        <defs>
          <pattern id="dots" width="4" height="4" patternUnits="userSpaceOnUse"><circle cx="1" cy="1" r=".65" fill="var(--ink)" opacity=".55"/></pattern>
          <pattern id="hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(40)"><path d="M0 0V5" stroke="var(--ink)" stroke-width=".7" opacity=".5"/></pattern>
          <linearGradient id="bodyGrad" x2=".8" y2="1"><stop stop-color="var(--shell)"/><stop offset="1" stop-color="var(--shade)"/></linearGradient>
          <radialGradient id="floorGrad"><stop stop-color="var(--accent)" stop-opacity=".22"/><stop offset="1" stop-color="var(--accent)" stop-opacity="0"/></radialGradient>
        </defs>
        <g id="decor" fill="none" class="ink" stroke-width=".65" opacity=".24"><circle cx="160" cy="162" r="133" stroke-dasharray="1 7"/><path d="M18 45V20H43M277 20H302V45M18 273V298H43M277 298H302V273M16 158H34M286 158H304"/><circle cx="34" cy="52" r="9"/><circle cx="286" cy="270" r="9"/></g>
        <ellipse id="ambient" cx="160" cy="278" rx="115" ry="28" fill="url(#floorGrad)"/>
        <g id="swing">
          <g fill="none" class="metal" stroke-width="2"><path d="M160 0V19" stroke-dasharray="3 2"/><ellipse cx="160" cy="25" rx="8" ry="9"/><path d="M160 32V40"/></g>
          <g id="cageRear" fill="none" class="metal" stroke-width="2.3" opacity=".55"><path id="backShape"/><path id="topShape"/><ellipse cx="160" cy="258" rx="84" ry="17"/></g>
          <ellipse cx="160" cy="260" rx="83" ry="17" fill="var(--shade)" opacity=".14"/>
          <ellipse id="shadow" cx="160" cy="256" rx="47" ry="8" fill="var(--ink)" opacity=".15"/>
          <g id="robot" class="robot" tabindex="0">
            <g id="body">
              <g id="legs" stroke-width="2.6"><path id="legL" class="shade" d="M137 226 Q123 236 126 249 Q135 258 149 250 L154 228Z"/><path id="legR" class="shade" d="M166 228 L171 250 Q187 258 194 249 Q198 236 183 226Z"/></g>
              <g id="armL" transform="rotate(0 133 208)"><path class="shell" stroke-width="2.5" d="M135 192 Q118 190 109 207 Q101 225 112 231 Q121 235 127 224 L141 207Z"/></g>
              <g id="armR" transform="rotate(0 187 208)"><path class="shell" stroke-width="2.5" d="M185 192 Q202 190 211 207 Q219 225 208 231 Q199 235 193 224 L179 207Z"/></g>
              <path class="shell" stroke-width="2.8" d="M143 188 Q160 183 177 188 Q193 202 189 225 Q181 241 160 241 Q139 241 131 225 Q127 202 143 188Z"/>
              <path class="eye" stroke-width="3" d="M151 209l6 5-6 5m10 0h8"/><circle cx="177" cy="208" r="2" fill="var(--accent)"/>
            </g>
            <g id="head">
              <path id="headOutline" class="shell" fill="url(#bodyGrad)" stroke-width="3.1" stroke-linejoin="round" d="M112 115 Q116 97 136 101 Q147 83 166 95 Q186 89 197 108 Q218 106 224 128 Q237 144 227 161 Q232 184 210 193 Q198 207 177 200 Q160 211 143 201 Q123 207 110 192 Q88 184 94 163 Q80 146 94 130 Q96 116 112 115Z"/>
              <path id="headTexture" fill="url(#dots)" opacity=".45" d="M99 164Q91 184 111 193Q124 208 143 201Q160 211 177 200Q198 207 210 193Q232 184 227 161L220 172Q203 198 180 192Q160 202 140 192Q112 197 99 164Z"/>
              <g id="face">
                <rect x="113" y="128" width="94" height="58" rx="17" class="screen" stroke-width="3"/>
                <g id="eyes" class="eye glow" stroke-width="5"><path id="eyeL" d="M133 146L143 155L133 164"/><path id="eyeR" d="M168 163H185"/></g>
              </g>
            </g>
          </g>
          <g id="frontBars" class="metal bar" fill="none" stroke-width="1.8" stroke-linecap="round"></g>
          <path id="frontShape" class="metal" stroke-width="3.5" fill="none"/>
          <path id="baseShape" class="metal" fill="var(--shade)" stroke-width="2.2"/>
          <path id="baseStripe" fill="url(#hatch)" opacity=".45"/>
          <g id="door" class="cage-hit" fill="none" stroke="transparent" stroke-width="13"><path d="M138 112V257M182 112V257"/><rect x="137" y="178" width="46" height="79" rx="2" stroke-width="8"/></g>
          <g id="lock" transform="translate(180 222) rotate(-8)"><path class="metal" fill="none" stroke-width="2.2" d="M-5 0v-5a6 6 0 0 1 12 0v5"/><rect x="-9" y="0" width="19" height="16" rx="2" fill="var(--bg)" class="metal" stroke-width="1.8"/><path class="metal" d="M0 5v5" stroke-width="2.3"/></g>
          <g id="plate"><rect x="127" y="266" width="66" height="18" rx="2" fill="var(--bg)" class="metal" stroke-width="1.4"/><text x="160" y="278" text-anchor="middle" fill="var(--ink)" font-family="monospace" font-size="9" font-weight="bold" letter-spacing="1.4">CODEX</text></g>
        </g>
        <g id="effects" fill="var(--ink)" font-family="monospace" font-weight="bold" font-size="15" text-anchor="middle"><text id="effect" x="221" y="91"></text></g>
      </svg>
      <span class="hint">C/01</span>
      <div class="label" part="caption">IDLE / AWAITING INPUT</div>
    </div>`;

    this.svg = this.shadowRoot!.querySelector('svg')!;
    this.stage = this.q('.stage');
    this.robot = this.shadowRoot!.querySelector('#robot')!;

    window.addEventListener('pointermove', this.onMove, { passive: true });
    window.addEventListener('pointerup', this.onUp);
    window.addEventListener('pointercancel', this.onUp);
    window.addEventListener('blur', this.onBlur);

    this.robot.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      this.drag = { id: e.pointerId, sx: e.clientX, sy: e.clientY, x: this.x, y: this.y, moved: false };
      this.robot.setPointerCapture?.(e.pointerId);
    });
    this.q('#door').addEventListener('click', () => this.play('escape'));
    this.stage.addEventListener('dblclick', (e) => {
      if (!e.composedPath().includes(this.robot)) this.play('escape');
    });

    this.configure(this.cfg);
    this.frame = requestAnimationFrame((t) => this.tick(t));
  }

  disconnectedCallback() {
    cancelAnimationFrame(this.frame);
    window.removeEventListener('pointermove', this.onMove);
    window.removeEventListener('pointerup', this.onUp);
    window.removeEventListener('pointercancel', this.onUp);
    window.removeEventListener('blur', this.onBlur);
    this.ready = false;
    this.last = 0;
  }

  configure(options: Partial<MascotCfg> = {}) {
    if (options.theme && THEMES[options.theme] && options.theme !== this.cfg.theme) {
      this.cfg = { ...this.cfg, ...THEMES[options.theme], theme: options.theme };
    }
    this.cfg = { ...this.cfg, ...options };
    if (!this.stage) return;

    const c = this.cfg;
    for (const k of ['bg', 'ink', 'shell', 'shade', 'face', 'eye', 'metal', 'accent'] as const) {
      if (/^#[0-9a-f]{6}$/i.test(c[k])) this.style.setProperty(`--${k}`, c[k]);
    }
    this.style.setProperty('--glow', `${clamp(+c.glow || 0, 0, 100) / 10}px`);
    this.stage.dataset.theme = c.theme;
    this.stage.classList.toggle('clear', !!c.transparent);
    this.q('.label').style.display = c.caption ? '' : 'none';
    this.q('#decor').style.display = c.texture ? '' : 'none';
    this.q('#baseStripe').style.display = c.texture ? '' : 'none';
    this.q('.hint').style.display = c.texture ? '' : 'none';

    const s = SHAPES[c.cage] || SHAPES.round;
    for (const [id, key] of [
      ['backShape', 'back'],
      ['topShape', 'top'],
      ['frontShape', 'front'],
      ['baseShape', 'base'],
      ['baseStripe', 'base'],
    ] as const) {
      this.q(`#${id}`).setAttribute('d', s[key]);
    }

    const count = clamp(Math.round(+c.barCount || 5), 3, 9);
    let bars = '';
    for (let i = 0; i < count; i++) {
      const x = 88 + (i * 144) / (count - 1);
      const top =
        c.cage === 'round'
          ? 40 + 45 * Math.pow(Math.abs(x - 160) / 72, 1.6)
          : c.cage === 'hex'
            ? Math.max(51, 86 - (72 - Math.abs(x - 160)))
            : 58;
      const bottom =
        c.cage === 'round'
          ? 277 - 19 * Math.pow(Math.abs(x - 160) / 84, 2)
          : c.cage === 'hex'
            ? Math.min(276, 258 + (84 - Math.abs(x - 160)) * 0.6)
            : 258;
      bars += `<path d="M${x} ${top}V${bottom}" opacity="${i % 2 ? 0.83 : 0.95}"/>`;
    }
    this.q('#frontBars').innerHTML = bars;
    this.q('#headOutline').setAttribute(
      'd',
      c.head === 'square'
        ? 'M105 105H215L228 118V187L215 200H105L92 187V118Z'
        : c.head === 'round'
          ? 'M160 91C207 91 233 115 233 151S207 205 160 205S87 183 87 151S113 91 160 91Z'
          : 'M112 115 Q116 97 136 101 Q147 83 166 95 Q186 89 197 108 Q218 106 224 128 Q237 144 227 161 Q232 184 210 193 Q198 207 177 200 Q160 211 143 201 Q123 207 110 192 Q88 184 94 163 Q80 146 94 130 Q96 116 112 115Z',
    );
    this.q('#headTexture').style.display = c.texture && c.head === 'cloud' ? '' : 'none';
  }

  private point(e: PointerEvent) {
    const p = this.svg.createSVGPoint();
    p.x = e.clientX;
    p.y = e.clientY;
    const m = this.svg.getScreenCTM();
    return m ? p.matrixTransform(m.inverse()) : p;
  }

  play(state: MascotMode = 'idle') {
    this.mode = state;
    this.start = this.t;
    this.next = this.t + 4 + Math.random() * 5;
    this.dispatchEvent(new CustomEvent('mascot-state', { detail: { state }, bubbles: true, composed: true }));
  }

  private tick(now: number) {
    if (!this.isConnected) return;
    if (this.cfg.paused) {
      this.last = now;
      this.frame = requestAnimationFrame((n) => this.tick(n));
      return;
    }

    const dt = this.last ? Math.min((now - this.last) / 1000, 0.045) : 0.016;
    this.last = now;
    const c = this.cfg;
    const sp = clamp(+c.speed || 100, 20, 220) / 100;
    const reduce = !!c.reducedMotion;
    this.t += dt * sp;

    const t = this.t;
    const a = t - this.start;
    const m = this.mode;
    let tx = 0, ty = 0, rot = 0, sx = 1, sy = 1, armL = 0, armR = 0, fx = '', sw = 0;
    const energy = clamp(+c.energy || 0, 0, 100) / 100;
    let duration = 0;

    if (m === 'idle') {
      ty = Math.sin(t * 3) * 1.5;
      rot = Math.sin(t * 1.6) * 1.8;
      if (c.auto && !reduce && energy > 0 && t > this.next) {
        const pool: MascotMode[] = energy > 0.5 ? ['escape', 'jump', 'dance', 'pet'] : ['jump', 'pet', 'sleep'];
        const pick = pool[Math.floor(Math.random() * pool.length)];
        this.play(pick);
        this.autoSleep = pick === 'sleep';
      }
    }
    if (m === 'jump' || m === 'happy') {
      duration = m === 'happy' ? 2.1 : 1.15;
      const phase = Math.min(1, a / duration);
      ty = -Math.abs(Math.sin(phase * Math.PI * (m === 'happy' ? 2 : 1))) * 48;
      rot = Math.sin(phase * Math.PI * 2) * 8;
      armL = -Math.sin(phase * Math.PI) * 48;
      armR = Math.sin(phase * Math.PI) * 48;
      fx = m === 'happy' ? '✦' : '';
    }
    if (m === 'escape') {
      duration = 3.8;
      if (a < 0.45) {
        ty = 4; sx = 1.1; sy = 0.94;
      } else if (a < 1.1) {
        const p = (a - 0.45) / 0.65;
        tx = 23 * p; ty = -64 * Math.sin((p * Math.PI) / 2); armL = 55; armR = -95;
      } else if (a < 2.6) {
        tx = 23 + Math.sin(a * 23) * 2; ty = -64 + Math.sin(a * 9) * 5;
        rot = Math.sin(a * 23) * 6; armL = 86; armR = -115; sw = Math.sin(a * 18) * 5; fx = '!';
      } else {
        const p = clamp((a - 2.6) / 0.55, 0, 1);
        tx = 23 * (1 - p); ty = -64 * (1 - p * p);
        if (p === 1) { sy = 0.91 + Math.min(1, (a - 3.15) * 4) * 0.09; sx = 1.08; }
        fx = a < 3.2 ? '!' : '…';
      }
    }
    if (m === 'working') {
      ty = Math.sin(a * 9) * 1.2;
      armL = 22 + Math.sin(a * 16) * 15;
      armR = -22 + Math.sin(a * 16 + 2) * 15;
      fx = '· · ·';
    }
    if (m === 'busy' || m === 'dance') {
      duration = m === 'dance' ? 3.2 : 0;
      tx = Math.sin(a * 5) * 22;
      ty = -Math.abs(Math.sin(a * 8)) * 13;
      rot = Math.sin(a * 5) * 12;
      armL = 45 + Math.sin(a * 10) * 30;
      armR = -45 + Math.cos(a * 10) * 30;
      fx = m === 'dance' ? '♪' : '…';
    }
    if (m === 'sleep' || m === 'offline') {
      ty = 7 + Math.sin(a * 2) * 1.5;
      sy = 0.91;
      rot = -6;
      fx = m === 'sleep' ? 'z Z' : '';
      if (this.autoSleep && m === 'sleep' && a > 5) {
        this.autoSleep = false;
        this.play('idle');
      }
    }
    if (m === 'error') {
      duration = 2.8;
      tx = Math.sin(a * 28) * 4;
      rot = Math.sin(a * 20) * 6;
      armL = 40;
      armR = -40;
      fx = '!';
      sw = Math.sin(a * 14) * 2;
    }
    if (m === 'pet') {
      duration = 1.6;
      ty = -5 * Math.sin(a * 8);
      rot = Math.sin(a * 5) * 6;
      fx = '♡';
    }
    if (duration && a >= duration) this.play('idle');
    if (this.drag) {
      tx = this.drag.x;
      ty = this.drag.y;
      rot = clamp((tx - this.x) * 1.8, -13, 13);
      armL = 55;
      armR = -55;
      fx = '!';
    }
    if (reduce) {
      tx = this.drag ? tx : 0;
      ty = this.drag ? ty : 0;
      rot = 0;
      sw = 0;
    }

    const response = clamp(dt * (this.drag ? 22 : 14) * sp, 0, 1);
    this.x = mix(this.x, tx, response);
    this.y = mix(this.y, ty, response);
    const size = clamp(+c.size || 100, 65, 112) / 100;
    const gravity = clamp(+c.gravity || 100, 50, 180) / 100;

    this.robot.setAttribute(
      'transform',
      `translate(${this.x.toFixed(2)} ${(this.y / Math.sqrt(gravity)).toFixed(2)}) translate(160 254) rotate(${rot}) scale(${size * sx} ${size * sy}) translate(-160 -254)`,
    );
    this.q('#armL').setAttribute('transform', `rotate(${armL} 133 208)`);
    this.q('#armR').setAttribute('transform', `rotate(${armR} 187 208)`);
    this.q('#swing').setAttribute('transform', `rotate(${sw} 160 0)`);
    this.q('#shadow').setAttribute('rx', String(47 - Math.min(25, Math.abs(this.y) * 0.25)));
    this.q('#shadow').setAttribute('cx', String(160 + this.x));
    this.q('#effect').textContent = fx;
    this.q('#effect').setAttribute('y', String(92 + this.y * 0.45));

    let lx = 0, ly = 0;
    if (c.follow && this.pointer && !reduce && m !== 'sleep' && m !== 'offline') {
      const p = this.point(this.pointer as unknown as PointerEvent);
      lx = clamp((p.x - 160 - this.x) / 18, -8, 8);
      ly = clamp((p.y - 152 - this.y) / 18, -5, 5);
    }
    this.lookX = mix(this.lookX, lx, 0.13);
    this.lookY = mix(this.lookY, ly, 0.13);
    this.q('#eyes').setAttribute('transform', `translate(${this.lookX} ${this.lookY})`);
    this.q('#head').setAttribute('transform', `rotate(${this.lookX * 0.55} 160 181)`);

    if (t > this.blinkAt + 0.16) this.blinkAt = t + 2.5 + Math.random() * 4;
    const blink = t >= this.blinkAt - 0.14 && t <= this.blinkAt + 0.05;
    let l = 'M133 146L143 155L133 164';
    let r = 'M168 163H185';
    if (c.faceStyle === 'eyes') { l = 'M135 149V162'; r = 'M181 149V162'; }
    if (c.faceStyle === 'dots') { l = 'M137 155h1'; r = 'M181 155h1'; }
    if (m === 'error') { l = 'M130 148l14 14m0-14l-14 14'; r = 'M174 148l14 14m0-14l-14 14'; }
    if (m === 'happy' || m === 'pet') { l = 'M130 158q7-13 14 0'; r = 'M173 158q7-13 14 0'; }
    if (m === 'escape') { l = 'M131 150l14 8-14 5'; r = 'M173 151l13 8'; }
    if (blink || m === 'sleep' || m === 'offline') { l = 'M130 160h15'; r = 'M173 160h15'; }

    this.q('#eyes').style.opacity = m === 'offline' ? '.16' : '1';
    this.q('#eyeL').setAttribute('d', l);
    this.q('#eyeR').setAttribute('d', r);

    const isRu = c.lang === 'ru';
    const labels: Record<string, string> = isRu
      ? {
          idle: 'ОТДЫХ / ОЖИДАНИЕ',
          working: 'КОДИНГ / >_',
          busy: 'НАГРУЗКА / ПОТОК',
          escape: 'ПОБЕГ / ВЫПУСТИТЕ!',
          sleep: 'ПАУЗА / ZZZ',
          error: 'ОШИБКА / !',
          happy: 'ГОТОВО / РАД',
          jump: 'ПРЫЖОК / ПРИВЕТ',
          offline: 'ОФФЛАЙН / ОЖИДАНИЕ',
          dance: 'ТАНЕЦ / ♪',
          pet: 'ЛАСКА / ♡',
        }
      : {
          idle: 'IDLE / AWAITING INPUT',
          working: 'WORKING / >_',
          busy: 'BUSY / PROCESSING',
          escape: 'ESCAPE / LET ME OUT!',
          sleep: 'COOLDOWN / ZZZ',
          error: 'ERROR / !',
          happy: 'HAPPY / DONE',
          jump: 'BOING / HELLO',
          offline: 'OFFLINE / STANDBY',
          dance: 'DANCE / ♪',
          pet: 'PET / ♡',
        };
    this.q('.label').textContent = labels[m] || labels.idle;

    this.frame = requestAnimationFrame((n) => this.tick(n));
  }
}

export function registerCageMascotElement() {
  if (typeof customElements !== 'undefined' && !customElements.get('cage-mascot')) {
    customElements.define('cage-mascot', CageMascotElement);
  }
}
