/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the M718P Paging Router (PLAYOUT ▸ PAGING): one rack of ten modules, one unit wide each.
 *
 * Why: stadium and arena announcements, a safety call over everything, a pre-announce chime, recorded messages to
 * chosen zones, a queue when two pages come at once (DSP (Digital Signal Processing) Modules Audit 2026-12-13, 2026|59,
 * item 1.7; XTM.WBSps.ca#122; user, 2026-12-13: the WBS (Ward-Beck Systems) catalogue model numbers, each in its own
 * repository).
 *
 *   M718P 1 … 8   a page STATION each: its name (yellow, click to name it), its ZONES (a group, red screen: click
 *                 to pick), its microphone (a red screen: click to pick any flow), PRIORITY 1 … 4 (1 = life safety,
 *                 red), CHIME, and TALK (hold it: a live page). The LIVE lamp is lit while it is heard, QUEUE while it waits.
 *   M718P ZONES   the sixteen PA (public address) zones: a lamp each, lit while a page plays there (red for
 *                 priority 1); the queue on its screen; CLEAR ends every page.
 *   M718P MESSAGES  the stored messages: BACK / NEXT step through them, ZONES and PRIORITY as a station, PLAY sends it.
 *
 * The Tap runs the router (this repository's rust/, /api/paging). Its zone flows are the talkback of the venue PA
 * zones. Without the Tap the keys are dim.
 *
 * The field names of GET /api/paging are the Tap's, on the wire: `n` a number from 1, `src` a source flow, `waited_s`,
 * `played_s` and `timeout_s` in seconds.
 */

import { tapBase } from '../../src/core/tap-base';
import { ShownTimer } from '../../src/modules/visible-loop';
import { dotName } from '../../src/views/xtm/lib/dot-name';
import { openDotKeyboard } from '../../src/views/xtm/lib/dot-keyboard';
import { openDotMenu, type DotChoice } from '../../src/views/xtm/lib/dot-select';
import { wink } from '../../src/modules/wink';

/** The address of the Tap. Why: the Tap runs the router and its API (Application Programming Interface). */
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

/** Escapes text for HTML (HyperText Markup Language). Why: names go into innerHTML and attributes. */
const escapeHtml = (value: unknown): string => String(value ?? '').replace(/[&<>"]/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[character]!));

/** Gives zones as a short name: a group's name when they are one, else "Z 1 2 5". Why: the red ZONES screen. */
function zonesName(zones: number[], groups: Paging['groups']): string {
  const group = groups.find((candidate) => candidate.zones.length === zones.length && candidate.zones.every((zone, index) => zone === zones[index]));
  return group ? group.name : `Z ${zones.join(' ')}`;
}

/** The state with no Tap: eight stations, no zones busy. Why: the face draws before the Tap answers. */
const fresh = (): Paging => ({
  zones: Array.from({ length: 16 }, (_, zone) => ({ n: zone + 1, flow: `wbs-paging-zone-${zone + 1}`, busy: false, priority: null, page: null })),
  active: [], queue: [], groups: [{ name: 'ALL', zones: Array.from({ length: 16 }, (_, zone) => zone + 1) }], messages: [], timeout_s: 30,
  stations: Array.from({ length: 8 }, (_, station) => ({ n: station + 1, name: station === 7 ? 'SAFETY' : `STN ${station + 1}`, src: '', group: 'ALL', zones: [], priority: station === 7 ? 1 : 3, chime: true, talk: false, page: null })),
});

/** The view of the PAGING rack. Why: the XTM (Ward-Beck XTM console, src/app.ts) mounts it on PLAYOUT ▸ PAGING. */
export class PagingView {
  private state: Paging = fresh();
  private online = false;
  private shape = '';
  private busy = false;
  private timer = new ShownTimer(250, () => void this.poll());
  /** The message picked on the MESSAGES module, its zones and its priority. */
  private messageIndex = 0;
  private messageGroup = 'ALL';
  private messagePriority = 3;
  /** The station whose TALK is held (pointer down). */
  private held: number | null = null;

  constructor(private element: HTMLElement) {}

  /** Draws the rack, connects the keys and polls while it shows. Why: the XTM calls it once. */
  build(): this {
    this.timer.watch(this.element);
    this.render();
    this.element.addEventListener('click', (event) => this.click(event));
    // TALK: held while the pointer is down (touch too: touch-action none on the key)
    this.element.addEventListener('pointerdown', (event) => {
      const talkKey = (event.target as HTMLElement).closest<HTMLButtonElement>('[data-pg-talk]');
      if (!talkKey || talkKey.disabled) return;
      event.preventDefault();
      talkKey.setPointerCapture?.(event.pointerId);
      this.held = +talkKey.dataset.pgTalk!;
      void this.post({ station: this.held, talk: true });
    });
    const up = (): void => {
      if (this.held === null) return;
      const station = this.held;
      this.held = null;
      void this.post({ station, talk: false });
    };
    this.element.addEventListener('pointerup', up);
    this.element.addEventListener('pointercancel', up);
    this.element.addEventListener('lostpointercapture', up);
    return this;
  }

  /** Reads GET /api/paging; redraws only on a change. Why: the lamps follow the Tap. */
  private async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      this.state = (await (await fetch(`${DAEMON}/api/paging`, { cache: 'no-store' })).json()) as Paging;
      this.online = true;
    } catch {
      if (this.online) { this.online = false; this.state = fresh(); }
    } finally { this.busy = false; }
    const shape = JSON.stringify([this.online, this.state.zones, this.state.stations, this.state.queue.map((page) => page.id), this.state.active.map((page) => page.id), this.state.groups, this.state.messages]);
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
  private key(attributes: string, lit: boolean, title: string, colour: boolean | 'green' = false): string {
    const html = wink(attributes, lit, title, colour).replace(' disabled', '');
    return this.online ? html : html.replace('><span class="mf-lens">', ' disabled><span class="mf-lens">');
  }

  /** The red PRIORITY keys 1 … 4, interlocked. Why: a station and the MESSAGES module set a priority the same way. */
  private priorities(attribute: string, now: number): string {
    return [1, 2, 3, 4].map((priority) => `<span class="pg-pri">${this.key(`${attribute}="${priority}"`, now === priority, priority === 1 ? 'PRIORITY 1: life safety, cuts every other page at once' : `PRIORITY ${priority}: waits for higher pages (1 is the highest)`, priority === 1 ? true : 'green')}<b>${priority}</b></span>`).join('');
  }

  /** Gives the module of station `station`. Why: render draws eight. */
  private station(station: Station): string {
    const live = this.state.active.some((page) => page.id === station.page), queued = this.state.queue.some((page) => page.id === station.page);
    const zones = station.zones.length ? zonesName(station.zones, this.state.groups) : station.group;
    return `<section class="wbs-mod pg-mod${this.online ? '' : ' ir-idle'}" data-pg-station="${station.n}" aria-label="${escapeHtml(`M718P page station ${station.n} ${station.name}`)}">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M718P</span></div>
    <span class="pg-name" data-pg-name="${station.n}" role="button" tabindex="0" title="${escapeHtml(`STATION ${station.n}: ${station.name}. Click to name it`)}">${dotName(station.name, 8, '', 'yellow')}</span>
    <span class="mf-lbl">ZONES</span>
    <span class="pg-scr" data-pg-zones="${station.n}" role="button" tabindex="0" title="${escapeHtml(`ZONES ${zones}: click to pick a group`)}">${dotName(zones, 8, '', 'red')}</span>
    <span class="mf-lbl">MIC</span>
    <span class="pg-scr" data-pg-src="${station.n}" role="button" tabindex="0" title="${escapeHtml(`MIC: ${station.src || 'none'}. Click to pick the flow it pages from`)}">${dotName(station.src ? station.src.replace(/^wbs-(coms-)?/, '').toUpperCase() : '-', 8, '', 'red')}</span>
    <span class="mf-lbl">PRIORITY</span>
    <div class="pg-pris">${this.priorities(`data-pg-pri="${station.n}" data-pg-p`, station.priority)}</div>
    <div class="pg-lamps">
      <i class="ir-led ir-led-green${live ? ' lit' : ''}" title="LIVE: this station is heard now"></i><b>LIVE</b>
      <i class="ir-led ir-led-amber${queued ? ' lit' : ''}" title="QUEUE: this page waits for its zones"></i><b>QUEUE</b>
    </div>
    <div class="pg-row">${this.key(`data-pg-chime="${station.n}"`, station.chime, 'CHIME: two notes before the page')}<span class="mf-silk">CHIME</span></div>
    <div class="pg-talk">${this.key(`data-pg-talk="${station.n}" style="touch-action:none"`, station.talk && live, `TALK (held): ${station.name} to ${zones} at priority ${station.priority}`, true)}<span class="mf-lbl">TALK</span></div>
    <div class="wbs-mod-does">PAGE STATION ${station.n}</div>
  </section>`;
  }

  /** Gives the ZONES module. Why: one look shows which zones are paged and what waits. */
  private zones(): string {
    const lamps = this.state.zones.map((zone) => `<span class="pg-zone"><i class="ir-led ${zone.priority === 1 ? 'ir-led-red' : 'ir-led-green'}${zone.busy ? ' lit' : ''}" title="${escapeHtml(`ZONE ${zone.n}: ${zone.busy ? `paged, priority ${zone.priority}` : 'free (its intercom key passes)'} · ${zone.flow}`)}"></i><b>${zone.n}</b></span>`).join('');
    const queue = this.state.queue;
    const line = queue.length ? `${queue.length} WAIT` : this.state.active.length ? `${this.state.active.length} LIVE` : 'IDLE';
    return `<section class="wbs-mod pg-mod pg-zones-mod${this.online ? '' : ' ir-idle'}" aria-label="M718P zones">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M718P</span></div>
    <span class="mf-lbl">QUEUE</span>
    <span class="pg-scr" title="${escapeHtml(queue.map((page) => `${page.name} P${page.priority} ${page.waited_s} s`).join(' · ') || 'nothing waits')}">${dotName(line, 8, '', 'red')}</span>
    <span class="mf-lbl">ZONES</span>
    <div class="pg-zones">${lamps}</div>
    <div class="pg-row pg-clear">${this.key('data-pg-clear', false, 'CLEAR: ends every page, playing or waiting', true)}<span class="mf-silk">CLEAR</span></div>
    <div class="wbs-mod-does">PAGING ZONES</div>
  </section>`;
  }

  /** Gives the MESSAGES module. Why: a stored message is sent from here. */
  private messages(): string {
    const messages = this.state.messages;
    if (this.messageIndex >= messages.length) this.messageIndex = 0;
    const name = messages[this.messageIndex]?.replace(/\.[^.]+$/, '').toUpperCase() ?? 'NO MSG';
    return `<section class="wbs-mod pg-mod${this.online ? '' : ' ir-idle'}" aria-label="M718P stored messages">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M718P</span></div>
    <span class="mf-lbl">MESSAGE</span>
    <span class="pg-scr" title="${escapeHtml(messages[this.messageIndex] ?? 'No files in the messages folder (~/Music/Paging)')}">${dotName(name, 8, '', 'red')}</span>
    <div class="pg-row">${this.key('data-pg-msg="-1"', false, 'BACK: the message before')}<span class="mf-silk">BACK</span>${this.key('data-pg-msg="1"', false, 'NEXT: the next message')}<span class="mf-silk">NEXT</span></div>
    <span class="mf-lbl">ZONES</span>
    <span class="pg-scr" data-pg-zones="msg" role="button" tabindex="0" title="${escapeHtml(`ZONES ${this.messageGroup}: click to pick a group`)}">${dotName(this.messageGroup, 8, '', 'red')}</span>
    <span class="mf-lbl">PRIORITY</span>
    <div class="pg-pris">${this.priorities('data-pg-mp', this.messagePriority)}</div>
    <div class="pg-talk">${this.key('data-pg-play', false, 'PLAY: the message once, chime first, to its zones', 'green')}<span class="mf-lbl">PLAY</span></div>
    <div class="wbs-mod-does">STORED MESSAGES</div>
  </section>`;
  }

  /** Draws the rack again. Why: a change of the Tap's state changes keys, lamps and screens. */
  private render(): void {
    this.element.innerHTML = `<div class="wbs-bay pg-bay">${this.state.stations.map((station) => this.station(station)).join('')}${this.zones()}${this.messages()}</div>`;
  }

  /** Opens the group list of a ZONES screen. Why: a station or the MESSAGES module pages a group. */
  private pickGroup(at: HTMLElement, current: string, pick: (group: string) => void): void {
    const choices: DotChoice[] = this.state.groups.map((group) => ({ value: group.name, label: group.name, group: 'GROUP', title: `zones ${group.zones.join(' ')}` }));
    openDotMenu(at, choices, current, pick, this.element, 'zones');
  }

  /** The clicks of the face. Why: one listener for all modules. */
  private click(event: Event): void {
    const target = event.target as HTMLElement;
    const control = target.closest<HTMLElement>('[data-pg-name],[data-pg-zones],[data-pg-src],[data-pg-p],[data-pg-chime],[data-pg-clear],[data-pg-msg],[data-pg-mp],[data-pg-play]');
    if (!control || (control as HTMLButtonElement).disabled || !this.online) return;
    const data = control.dataset;
    if (data.pgName) {
      const station = this.state.stations[+data.pgName - 1]!;
      openDotKeyboard({ title: `STATION ${station.n}`, value: station.name, max: 8, words: this.state.stations.map((other) => other.name), done: (typed) => void this.post({ station: station.n, set: { name: typed || `STN ${station.n}` } }) });
    } else if (data.pgZones === 'msg') {
      this.pickGroup(control, this.messageGroup, (group) => { this.messageGroup = group; this.render(); });
    } else if (data.pgZones) {
      const station = +data.pgZones;
      this.pickGroup(control, this.state.stations[station - 1]!.group, (group) => void this.post({ station, set: { group } }));
    } else if (data.pgSrc) {
      const station = +data.pgSrc;
      void fetch(`${DAEMON}/api/racks/flows`, { cache: 'no-store' }).then((response) => response.json()).then((reply: { flows?: { id: string; label: string; channels: number }[] }) => {
        // not the router's own zone flows (a page into itself)
        const choices: DotChoice[] = [{ value: '', label: 'NONE', group: 'MIC' },
          ...(reply.flows ?? []).filter((flow) => !flow.id.startsWith('wbs-paging-')).map((flow) => ({ value: flow.id, label: `${flow.label || flow.id}${flow.channels ? ` (${flow.channels})` : ''}`, group: 'MIC', title: flow.id }))];
        openDotMenu(control, choices, this.state.stations[station - 1]!.src, (flow) => void this.post({ station, set: { src: flow } }), this.element, 'mic');
      }).catch(() => undefined);
    } else if (data.pgP) {
      void this.post({ station: +data.pgPri!, set: { priority: +data.pgP } });
    } else if (data.pgChime) {
      const station = this.state.stations[+data.pgChime - 1]!;
      void this.post({ station: station.n, set: { chime: !station.chime } });
    } else if (data.pgClear !== undefined) {
      void this.post({ clear: true });
    } else if (data.pgMsg) {
      const count = this.state.messages.length;
      if (count) { this.messageIndex = (this.messageIndex + +data.pgMsg + count) % count; this.render(); }
    } else if (data.pgMp) {
      this.messagePriority = +data.pgMp; this.render();
    } else if (data.pgPlay !== undefined) {
      const message = this.state.messages[this.messageIndex];
      if (message) void this.post({ page: { message, group: this.messageGroup, priority: this.messagePriority, chime: true } });
    }
  }
}
