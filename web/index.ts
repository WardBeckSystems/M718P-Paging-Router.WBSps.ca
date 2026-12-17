/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the M718P Paging Router (PLAYOUT ▸ PAGING): one rack of ten modules, one unit wide each.
 *
 * Why: stadium and arena announcements, a safety call over everything, a pre-announce chime, recorded messages to
 * chosen zones, a queue when two pages come at once (DSP Modules Audit 2026-12-13, 2026|59, item 1.7;
 * XTM.WBSps.ca#122; user, 2026-12-13: "use WBS catalogue model numbers", "each deserves its own repo").
 *
 *   M718P 1 … 8   a page STATION each: its name (yellow, click to name it), its ZONES (a group, red screen: click
 *                 to pick), its MIC (red screen: click to pick any flow), PRIORITY 1 … 4 (1 = life safety, red),
 *                 CHIME, and TALK (hold it: a live page). The LIVE lamp is lit while it is heard, QUEUE while it waits.
 *   M718P ZONES   the sixteen PA zones: a lamp each, lit while a page plays there (red for priority 1); the queue
 *                 on its screen; CLEAR ends every page.
 *   M718P MSG     the stored messages: BACK / NEXT step through them, ZONES and PRIORITY as a station, PLAY sends it.
 *
 * The Tap runs the router (this repo's rust/, /api/paging). Its zone flows are the talkback of the venue PA zones.
 * Without the Tap the keys are dim.
 */

import { tapBase } from '../../src/core/tap-base';
import { ShownTimer } from '../../src/modules/visible-loop';
import { dotName } from '../../src/views/xtm/lib/dot-name';
import { openDotKeyboard } from '../../src/views/xtm/lib/dot-keyboard';
import { openDotMenu, type DotChoice } from '../../src/views/xtm/lib/dot-select';
import { wink } from '../../src/modules/wink';

/** The address of the Tap. Why: the Tap runs the router and its API. */
const DAEMON = tapBase();

/** A page in GET /api/paging. */
interface Page { id: number; name: string; zones: number[]; priority: number; chime: boolean; kind: 'live' | 'message'; waited_s: number; played_s: number | null }
/** A station in GET /api/paging. */
interface Station { n: number; name: string; src: string; group: string; zones: number[]; priority: number; chime: boolean; talk: boolean; page: number | null }
/** GET /api/paging. */
interface Paging {
  zones: { n: number; flow: string; busy: boolean; priority: number | null; page: number | null }[];
  active: Page[]; queue: Page[]; stations: Station[]; groups: { name: string; zones: number[] }[]; messages: string[]; timeout_s: number;
}

/** Escapes text for HTML. Why: names go into innerHTML and attributes. */
const esc = (v: unknown): string => String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));

/** Gives zones as a short name: a group's name when they are one, else "Z 1 2 5". Why: the red ZONES screen. */
function zonesName(zones: number[], groups: Paging['groups']): string {
  const g = groups.find((x) => x.zones.length === zones.length && x.zones.every((z, i) => z === zones[i]));
  return g ? g.name : `Z ${zones.join(' ')}`;
}

/** The state with no Tap: eight stations, no zones busy. Why: the face draws before the Tap answers. */
const fresh = (): Paging => ({
  zones: Array.from({ length: 16 }, (_, k) => ({ n: k + 1, flow: `wbs-paging-zone-${k + 1}`, busy: false, priority: null, page: null })),
  active: [], queue: [], groups: [{ name: 'ALL', zones: Array.from({ length: 16 }, (_, k) => k + 1) }], messages: [], timeout_s: 30,
  stations: Array.from({ length: 8 }, (_, k) => ({ n: k + 1, name: k === 7 ? 'SAFETY' : `STN ${k + 1}`, src: '', group: 'ALL', zones: [], priority: k === 7 ? 1 : 3, chime: true, talk: false, page: null })),
});

/** The view of the PAGING rack. Why: the XTM (src/app.ts) mounts it on PLAYOUT ▸ PAGING. */
export class PagingView {
  private s: Paging = fresh();
  private online = false;
  private shape = '';
  private busy = false;
  private timer = new ShownTimer(250, () => void this.poll());
  /** The message picked on the MSG module, its zones and its priority. */
  private msg = 0;
  private msgGroup = 'ALL';
  private msgPriority = 3;
  /** The station whose TALK is held (pointer down). */
  private held: number | null = null;

  constructor(private el: HTMLElement) {}

  /** Draws the rack, connects the keys and polls while it shows. Why: the XTM calls it once. */
  build(): this {
    this.timer.watch(this.el);
    this.render();
    this.el.addEventListener('click', (e) => this.click(e));
    // TALK: held while the pointer is down (touch too: touch-action none on the key)
    this.el.addEventListener('pointerdown', (e) => {
      const b = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-pg-talk]');
      if (!b || b.disabled) return;
      e.preventDefault();
      b.setPointerCapture?.(e.pointerId);
      this.held = +b.dataset.pgTalk!;
      void this.post({ station: this.held, talk: true });
    });
    const up = (): void => {
      if (this.held === null) return;
      const n = this.held;
      this.held = null;
      void this.post({ station: n, talk: false });
    };
    this.el.addEventListener('pointerup', up);
    this.el.addEventListener('pointercancel', up);
    this.el.addEventListener('lostpointercapture', up);
    return this;
  }

  /** Reads GET /api/paging; redraws only on a change. Why: the lamps follow the Tap. */
  private async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      const s = (await (await fetch(`${DAEMON}/api/paging`, { cache: 'no-store' })).json()) as Paging;
      this.s = s;
      this.online = true;
    } catch {
      if (this.online) { this.online = false; this.s = fresh(); }
    } finally { this.busy = false; }
    const shape = JSON.stringify([this.online, this.s.zones, this.s.stations, this.s.queue.map((q) => q.id), this.s.active.map((a) => a.id), this.s.groups, this.s.messages]);
    if (shape !== this.shape) { this.shape = shape; this.render(); }
  }

  /** Sends a POST /api/paging, then polls. Why: each key changes the router. */
  private async post(body: Record<string, unknown>): Promise<void> {
    try {
      await fetch(`${DAEMON}/api/paging`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    } catch { /* the Tap is away: the keys are dim */ }
    void this.poll();
  }

  /** A wink key, live when the Tap answers. Why: the kit's wink is dim unless its own rack is online. */
  private key(attrs: string, lit: boolean, title: string, colour: boolean | 'green' = false): string {
    const k = wink(attrs, lit, title, colour).replace(' disabled', '');
    return this.online ? k : k.replace('><span class="mf-lens">', ' disabled><span class="mf-lens">');
  }

  /** The red PRIORITY keys 1 … 4, interlocked. Why: a station and the MSG module set a priority the same way. */
  private priorities(attr: string, now: number): string {
    return [1, 2, 3, 4].map((p) => `<span class="pg-pri">${this.key(`${attr}="${p}"`, now === p, p === 1 ? 'PRIORITY 1: life safety, cuts every other page at once' : `PRIORITY ${p}: waits for higher pages (1 is the highest)`, p === 1 ? true : 'green')}<b>${p}</b></span>`).join('');
  }

  /** Gives the module of station `st`. Why: render draws eight. */
  private station(st: Station): string {
    const live = this.s.active.some((a) => a.id === st.page), queued = this.s.queue.some((q) => q.id === st.page);
    const zones = st.zones.length ? zonesName(st.zones, this.s.groups) : st.group;
    return `<section class="wbs-mod pg-mod${this.online ? '' : ' ir-idle'}" data-pg-station="${st.n}" aria-label="${esc(`M718P page station ${st.n} ${st.name}`)}">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M718P</span></div>
    <span class="pg-name" data-pg-name="${st.n}" role="button" tabindex="0" title="${esc(`STATION ${st.n}: ${st.name}. Click to name it`)}">${dotName(st.name, 8, '', 'yellow')}</span>
    <span class="mf-lbl">ZONES</span>
    <span class="pg-scr" data-pg-zones="${st.n}" role="button" tabindex="0" title="${esc(`ZONES ${zones}: click to pick a group`)}">${dotName(zones, 8, '', 'red')}</span>
    <span class="mf-lbl">MIC</span>
    <span class="pg-scr" data-pg-src="${st.n}" role="button" tabindex="0" title="${esc(`MIC: ${st.src || 'none'}. Click to pick the flow it pages from`)}">${dotName(st.src ? st.src.replace(/^wbs-(coms-)?/, '').toUpperCase() : '-', 8, '', 'red')}</span>
    <span class="mf-lbl">PRIORITY</span>
    <div class="pg-pris">${this.priorities(`data-pg-pri="${st.n}" data-pg-p`, st.priority)}</div>
    <div class="pg-lamps">
      <i class="ir-led ir-led-green${live ? ' lit' : ''}" title="LIVE: this station is heard now"></i><b>LIVE</b>
      <i class="ir-led ir-led-amber${queued ? ' lit' : ''}" title="QUEUE: this page waits for its zones"></i><b>QUEUE</b>
    </div>
    <div class="pg-row">${this.key(`data-pg-chime="${st.n}"`, st.chime, 'CHIME: two notes before the page')}<span class="mf-silk">CHIME</span></div>
    <div class="pg-talk">${this.key(`data-pg-talk="${st.n}" style="touch-action:none"`, st.talk && live, `TALK (held): ${st.name} to ${zones} at priority ${st.priority}`, true)}<span class="mf-lbl">TALK</span></div>
    <div class="wbs-mod-does">PAGE STATION ${st.n}</div>
  </section>`;
  }

  /** Gives the ZONES module. Why: one look shows which zones are paged and what waits. */
  private zones(): string {
    const lamps = this.s.zones.map((z) => `<span class="pg-zone"><i class="ir-led ${z.priority === 1 ? 'ir-led-red' : 'ir-led-green'}${z.busy ? ' lit' : ''}" title="${esc(`ZONE ${z.n}: ${z.busy ? `paged, priority ${z.priority}` : 'free (its intercom key passes)'} · ${z.flow}`)}"></i><b>${z.n}</b></span>`).join('');
    const q = this.s.queue;
    const line = q.length ? `${q.length} WAIT` : this.s.active.length ? `${this.s.active.length} LIVE` : 'IDLE';
    return `<section class="wbs-mod pg-mod pg-zones-mod${this.online ? '' : ' ir-idle'}" aria-label="M718P zones">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M718P</span></div>
    <span class="mf-lbl">QUEUE</span>
    <span class="pg-scr" title="${esc(q.map((p) => `${p.name} P${p.priority} ${p.waited_s} s`).join(' · ') || 'nothing waits')}">${dotName(line, 8, '', 'red')}</span>
    <span class="mf-lbl">ZONES</span>
    <div class="pg-zones">${lamps}</div>
    <div class="pg-row pg-clear">${this.key('data-pg-clear', false, 'CLEAR: ends every page, playing or waiting', true)}<span class="mf-silk">CLEAR</span></div>
    <div class="wbs-mod-does">PAGING ZONES</div>
  </section>`;
  }

  /** Gives the MSG module. Why: a stored message is sent from here. */
  private messages(): string {
    const m = this.s.messages;
    if (this.msg >= m.length) this.msg = 0;
    const name = m[this.msg]?.replace(/\.[^.]+$/, '').toUpperCase() ?? 'NO MSG';
    return `<section class="wbs-mod pg-mod${this.online ? '' : ' ir-idle'}" aria-label="M718P stored messages">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M718P</span></div>
    <span class="mf-lbl">MESSAGE</span>
    <span class="pg-scr" title="${esc(m[this.msg] ?? 'No files in the messages folder (~/Music/Paging)')}">${dotName(name, 8, '', 'red')}</span>
    <div class="pg-row">${this.key('data-pg-msg="-1"', false, 'BACK: the message before')}<span class="mf-silk">BACK</span>${this.key('data-pg-msg="1"', false, 'NEXT: the next message')}<span class="mf-silk">NEXT</span></div>
    <span class="mf-lbl">ZONES</span>
    <span class="pg-scr" data-pg-zones="msg" role="button" tabindex="0" title="${esc(`ZONES ${this.msgGroup}: click to pick a group`)}">${dotName(this.msgGroup, 8, '', 'red')}</span>
    <span class="mf-lbl">PRIORITY</span>
    <div class="pg-pris">${this.priorities('data-pg-mp', this.msgPriority)}</div>
    <div class="pg-talk">${this.key('data-pg-play', false, 'PLAY: the message once, chime first, to its zones', 'green')}<span class="mf-lbl">PLAY</span></div>
    <div class="wbs-mod-does">STORED MESSAGES</div>
  </section>`;
  }

  /** Draws the rack again. Why: a change of the Tap's state changes keys, lamps and screens. */
  private render(): void {
    this.el.innerHTML = `<div class="wbs-bay pg-bay">${this.s.stations.map((st) => this.station(st)).join('')}${this.zones()}${this.messages()}</div>`;
  }

  /** Opens the group list of a ZONES screen. Why: a station or the MSG module pages a group. */
  private pickGroup(at: HTMLElement, current: string, pick: (g: string) => void): void {
    const choices: DotChoice[] = this.s.groups.map((g) => ({ value: g.name, label: g.name, group: 'GROUP', title: `zones ${g.zones.join(' ')}` }));
    openDotMenu(at, choices, current, pick, this.el, 'zones');
  }

  /** The clicks of the face. Why: one listener for all modules. */
  private click(e: Event): void {
    const t = e.target as HTMLElement;
    const b = t.closest<HTMLElement>('[data-pg-name],[data-pg-zones],[data-pg-src],[data-pg-p],[data-pg-chime],[data-pg-clear],[data-pg-msg],[data-pg-mp],[data-pg-play]');
    if (!b || (b as HTMLButtonElement).disabled || !this.online) return;
    const d = b.dataset;
    if (d.pgName) {
      const st = this.s.stations[+d.pgName - 1]!;
      openDotKeyboard({ title: `STATION ${st.n}`, value: st.name, max: 8, words: this.s.stations.map((x) => x.name), done: (v) => void this.post({ station: st.n, set: { name: v || `STN ${st.n}` } }) });
    } else if (d.pgZones === 'msg') {
      this.pickGroup(b, this.msgGroup, (g) => { this.msgGroup = g; this.render(); });
    } else if (d.pgZones) {
      const n = +d.pgZones;
      this.pickGroup(b, this.s.stations[n - 1]!.group, (g) => void this.post({ station: n, set: { group: g } }));
    } else if (d.pgSrc) {
      const n = +d.pgSrc;
      void fetch(`${DAEMON}/api/racks/flows`, { cache: 'no-store' }).then((r) => r.json()).then((f: { flows?: { id: string; label: string; channels: number }[] }) => {
        // not the router's own zone flows (a page into itself)
        const choices: DotChoice[] = [{ value: '', label: 'NONE', group: 'MIC' },
          ...(f.flows ?? []).filter((x) => !x.id.startsWith('wbs-paging-')).map((x) => ({ value: x.id, label: `${x.label || x.id}${x.channels ? ` (${x.channels})` : ''}`, group: 'MIC', title: x.id }))];
        openDotMenu(b, choices, this.s.stations[n - 1]!.src, (v) => void this.post({ station: n, set: { src: v } }), this.el, 'mic');
      }).catch(() => undefined);
    } else if (d.pgP) {
      void this.post({ station: +d.pgPri!, set: { priority: +d.pgP } });
    } else if (d.pgChime) {
      const st = this.s.stations[+d.pgChime - 1]!;
      void this.post({ station: st.n, set: { chime: !st.chime } });
    } else if (d.pgClear !== undefined) {
      void this.post({ clear: true });
    } else if (d.pgMsg) {
      const n = this.s.messages.length;
      if (n) { this.msg = (this.msg + +d.pgMsg + n) % n; this.render(); }
    } else if (d.pgMp) {
      this.msgPriority = +d.pgMp; this.render();
    } else if (d.pgPlay !== undefined) {
      const m = this.s.messages[this.msg];
      if (m) void this.post({ page: { message: m, group: this.msgGroup, priority: this.msgPriority, chime: true } });
    }
  }
}
