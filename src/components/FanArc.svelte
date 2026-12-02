<script lang="ts">
  // The arc of a fan: its items on a circle, each joined to the source by a curved line that draws
  // itself, a glowing dot at its end; the arc fades at its ends and scrolls (Tree moves `arc.at`). Only the items on
  // the arc are drawn, and the focused one wherever it is.
  // By the keys the arc is one Tab stop (a roving tabindex): its focused item, else the one in its middle; the arrows
  // up and down, Page Up and Down, Home and End move along it (Tree), the arrows across walk the item's own
  // controls (a word, its "+" and its "☆").
  import type { Snippet } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { draw, fade } from "svelte/transition";
  import { across, rove } from "../lib/roving";
  import { type Arc, curve, drawn, place, ROW_INSET } from "../lib/tree";

  interface Props {
    arc: Arc;
    n: number;
    /** where the lines start */
    from: { x: number; y: number };
    label: string;
    key: (i: number) => string;
    /** false: the items come by scrolling, drawn at once */
    motion: boolean;
    width?: (i: number) => number;
    dim?: (i: number) => boolean;
    /** an item took the focus */
    onfocus: (i: number) => void;
    row: Snippet<[number]>;
    /** where the items' text ends (a page card beside the fan) */
    end: number;
  }
  let { arc, n, from, label, key, motion, width, dim, onfocus, row, end }: Props = $props();
  const uid = $props.id();

  let kept = $state(-1);
  const ids = $derived(drawn(arc, n, kept));
  const time = (ms: number) => (motion && !prefersReducedMotion.current ? ms : 0);
  // the fan unfolds from its middle
  const delay = (i: number) => time(Math.min(Math.abs(i - arc.at) * 25, 300));

  let list: HTMLUListElement | undefined = $state();
  /** the item in the Tab order */
  const current = $derived(kept >= 0 ? kept : arc.at);
  // after each drawing: one control of the current item takes Tab (the focused one, else its first), no other
  $effect(() => {
    void ids;
    const at = current;
    rove(list?.querySelectorAll<HTMLElement>(":scope > li") ?? [], (row) => Number(row.dataset.index) === at);
  });

  function focusin(e: FocusEvent): void {
    const i = Number((e.target as Element).closest<HTMLElement>("[data-index]")?.dataset.index ?? -1);
    if (i < 0) return;
    kept = i;
    // by the keyboard only: a click's focus moving the arc would take the item from under the pointer
    if ((e.target as Element).matches(":focus-visible")) onfocus(i);
  }
  function focusout(e: FocusEvent): void {
    if (!(e.currentTarget as Element).contains(e.relatedTarget as Node | null)) kept = -1;
  }
</script>

<!-- each line luminous: a soft wide stroke under a fine one that brightens towards its tip, the tip lit once drawn -->
<svg class="fan" aria-hidden="true">
  <defs>
    <linearGradient id="{uid}-ray" gradientUnits="userSpaceOnUse" x1={from.x} x2={arc.cx + arc.r}>
      <stop offset="0" style:stop-color="var(--ray)" stop-opacity="0.1" />
      <stop offset="1" style:stop-color="var(--ray)" stop-opacity="0.9" />
    </linearGradient>
  </defs>
  {#each ids as i (key(i))}
    {@const p = place(arc, i)}
    {@const d = curve(from.x, from.y, p.x, p.y)}
    {@const w = width?.(i) ?? 1}
    {#if p.opacity > 0}
      <g style:opacity={p.opacity} class:dim={dim?.(i)}>
        <path class="under" {d} stroke-width={w * 3 + 2} in:fade={{ duration: time(500), delay: delay(i) }} />
        <path
          class="line"
          {d}
          stroke="url(#{uid}-ray)"
          stroke-width={w}
          in:draw={{ duration: time(500), delay: delay(i) }}
        />
        <g in:fade={{ duration: time(200), delay: delay(i) + time(400) }}>
          <circle class="tip" cx={p.x} cy={p.y} r="6" />
          <circle class="dot" cx={p.x} cy={p.y} r="2.2" />
        </g>
      </g>
    {/if}
  {/each}
</svg>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions: the arrows across, for the buttons in it -->
<ul
  class="arc"
  aria-label={label}
  data-at={arc.at}
  bind:this={list}
  onfocusin={focusin}
  onfocusout={focusout}
  onkeydown={(e) => across(e, "[data-index]")}
>
  {#each ids as i (key(i))}
    {@const p = place(arc, i)}
    <li
      class="row"
      data-index={i}
      style:inset-inline-start="{p.x + ROW_INSET}px"
      style:inset-block-start="{p.y - arc.step / 2}px"
      style:height="{arc.step}px"
      style:max-width="{Math.max(end - p.x - ROW_INSET, 0)}px"
      style:opacity={p.opacity}
      in:fade={{ duration: time(300), delay: delay(i) + time(150) }}
    >
      {@render row(i)}
    </li>
  {/each}
</ul>

<style>
  .arc {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    position: absolute;
    display: flex;
    align-items: center;
    gap: 0.4em;
    white-space: nowrap;
    overflow: hidden;
  }
  /* an item the focus is on, or under the pointer, shows whole even where the arc fades */
  .row:hover,
  .row:focus-within {
    opacity: 1 !important;
  }
  /* the lines and tips: the fan's look (styles.css) */
</style>
