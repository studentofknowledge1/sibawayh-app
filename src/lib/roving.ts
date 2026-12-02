// A list read by the keys as one Tab stop (a roving tabindex: the fan's arcs and cards): one control of
// its current row takes Tab, no other; the arrows across walk the row's own controls (FanArc, Tree).

const FOCUSABLE = "button, a[href], input, select";

/** A row's controls that take the focus, in order. */
export const controls = (row: Element): HTMLElement[] =>
  [...row.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((c) => !(c as HTMLButtonElement).disabled);

/** Puts the current row's focused control in the Tab order, else its first, and every other control of the rows out. */
export function rove(rows: Iterable<HTMLElement>, current: (row: HTMLElement) => boolean): void {
  for (const row of rows) {
    const mine = current(row) ? controls(row) : [];
    const tab = mine.find((c) => c === document.activeElement) ?? mine[0];
    for (const c of row.querySelectorAll<HTMLElement>(FOCUSABLE)) c.tabIndex = c === tab ? 0 : -1;
  }
}

/** The arrows across, in a row (`row`, a selector): the next control towards the line's end, or back, in the
 * interface's direction. */
export function across(e: KeyboardEvent, row: string): void {
  if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
  const at = (e.target as Element).closest<HTMLElement>(row);
  if (!at) return;
  const all = controls(at);
  const i = all.indexOf(e.target as HTMLElement);
  const rtl = getComputedStyle(at).direction === "rtl";
  const to = all[i + (e.key === "ArrowRight" !== rtl ? 1 : -1)];
  if (i < 0 || !to) return;
  e.preventDefault();
  to.focus();
}
