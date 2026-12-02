// The side panel: one at a time, beside the tabs. A node's translations or all of them, the
// settings, the history and the bookmarks, the export and import of user.db, the trail to report a
// problem.
import { tick } from "svelte";
import * as api from "./api";
import type { Mark, NodeKind } from "./api";
import { plain } from "./text";
import { reason, type Said, t } from "./ui.svelte";

/** A node of the tree that takes translations and bookmarks: an item or a word, by UUID. */
export interface PanelNode {
  kind: NodeKind;
  id: string;
  label: string;
}

export type Panel =
  | { kind: "translations"; node?: PanelNode }
  | { kind: "settings" }
  | { kind: "history" }
  | { kind: "bookmarks" }
  | { kind: "data" }
  | { kind: "report" };

/** A word under the header after a bookmark, or a copy that failed: its key, so it follows the interface's language (cleared by the next
 * lookup or panel); `changed` counts the writes an open panel shows (a lookup into the history, a bookmark). */
export type Notice = "bookmarked" | "alreadyBookmarked" | "unbookmarked" | "nothingSelected";

export const panel = $state<{ open?: Panel; notice?: { key: Notice } | { error: unknown }; changed: number }>({
  changed: 0,
});

/** What had the focus when the panel opened: it gets it back when the panel closes (a menu's entry, gone with its
 * menu, gives its place to the menu's button: `from`). */
let opener: HTMLElement | undefined;

/** Opens a panel in place of the one shown; the panel takes the focus (SidePanel). */
export function openPanel(p: Panel, from?: HTMLElement): void {
  opener = from ?? (document.activeElement instanceof HTMLElement ? document.activeElement : undefined);
  panel.open = p;
  panel.notice = undefined;
}
/** Closes the panel and gives the focus back to what opened it, where it still is. */
export function closePanel(): void {
  panel.open = undefined;
  if (opener?.isConnected) opener.focus();
  opener = undefined;
}

/** The items and words bookmarked, by UUID: the tree's "☆" shows them filled. Kept by `loadMarks`, again on
 * every change of user.db (`changed`). */
export const marks = $state({ ids: new Set<string>() });
let asked = 0;
export async function loadMarks(): Promise<void> {
  const mine = ++asked;
  try {
    const list = await api.bookmarks();
    if (mine === asked) marks.ids = new Set(list.flatMap((b) => (b.mark.kind === "page" ? [] : [b.mark.id])));
  } catch {
    // the stars stay as they were; the bookmarks panel says what failed
  }
}

/** Bookmarks a node or a page, and says so; one bookmarked already is said apart (the API's 409). */
export async function bookmark(mark: Mark): Promise<void> {
  panel.notice = undefined;
  try {
    await api.addBookmark(mark);
    panel.notice = { key: "bookmarked" };
    panel.changed++;
  } catch (e) {
    const already = e instanceof api.ApiError && e.status === 409;
    panel.notice = already ? { key: "alreadyBookmarked" } : { error: e };
    if (already) panel.changed++;
  }
}

/** The tree's "☆": bookmarks a node, or removes its bookmark when it has one (`marks`), and says so. `marks` may be
 * behind user.db (a program on the loopback API changing it): a bookmark gone already is made again, as asked. */
export async function toggleMark(mark: { kind: NodeKind; id: string }): Promise<void> {
  if (!marks.ids.has(mark.id)) return bookmark(mark);
  panel.notice = undefined;
  try {
    await api.deleteBookmark(mark);
    panel.notice = { key: "unbookmarked" };
    panel.changed++;
  } catch (e) {
    if (e instanceof api.ApiError && e.status === 404) return bookmark(mark);
    panel.notice = { error: e };
  }
}

/** «نُسخ.» after a copy: where the control that copied was on screen, for `COPIED_MS` (Copied); `n`
 * counts the copies, so a copy made while one is shown starts its own. */
export const copied = $state<{ shown?: { at: DOMRect; n: number } }>({});
export const COPIED_MS = 1500;
let copies = 0;
let hide: ReturnType<typeof setTimeout> | undefined;

/** Puts a text on the clipboard (the web Clipboard API), as the db has it (`plain`), and says so beside
 * `from`, the control that copied (taken now: a menu's entry goes with its menu). */
export async function copy(text: string, from: Element): Promise<void> {
  let at = from.getBoundingClientRect();
  panel.notice = undefined;
  // the last «نُسخ.» gone first, so the live region says the next one again
  copied.shown = undefined;
  clearTimeout(hide);
  await tick();
  // measured again where the control is still there: the notice gone from the bar has moved it up
  if (from.isConnected) at = from.getBoundingClientRect();
  try {
    await navigator.clipboard.writeText(plain(text));
    copied.shown = { at, n: ++copies };
    hide = setTimeout(() => (copied.shown = undefined), COPIED_MS);
  } catch (e) {
    panel.notice = { error: e };
  }
}

/** A list the API gives, reloaded after an action and whenever user.db changes (`changed`): an open panel stays
 * current. Call `watch` from a component's script. */
export function listed<T>(get: () => Promise<T[]>) {
  const s = $state({ list: undefined as T[] | undefined, error: undefined as Said });
  async function run(action?: () => Promise<unknown>): Promise<void> {
    s.error = undefined;
    try {
      await action?.();
      s.list = await get();
    } catch (e) {
      s.error = () => t().error(reason(e));
    }
  }
  function watch(): void {
    $effect(() => {
      void panel.changed;
      void run();
    });
  }
  return { s, run, watch };
}
