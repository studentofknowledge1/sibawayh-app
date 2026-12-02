<script lang="ts">
  // «نُسخ.» after a copy: a small bubble beside the control that copied, fixed over the page (the
  // layout never moves), faded out at the end of its time, shown and hidden only where motion is reduced; said by a
  // polite live region, present from the start so the webview announces each copy.
  import { copied, COPIED_MS } from "../lib/panel.svelte";
  import { t } from "../lib/ui.svelte";

  /** its distance from the control; the room it needs above it, else it goes below (px) */
  const GAP = 6;
  const ROOM = 48;

  /** Above the control (below it near the top of the window), from the side of the window it is nearer to: its start
   * aligned with the control's start, or its end with the control's end. */
  const place = $derived.by(() => {
    const at = copied.shown?.at;
    if (!at) return undefined;
    const { clientWidth: width, clientHeight: height, dir } = document.documentElement;
    const rtl = dir === "rtl";
    const start = rtl ? width - at.right : at.left;
    const end = rtl ? at.left : width - at.right;
    const above = at.top > ROOM;
    return {
      start: start <= end ? `${start}px` : undefined,
      end: start <= end ? undefined : `${end}px`,
      blockStart: above ? undefined : `${at.bottom + GAP}px`,
      blockEnd: above ? `${height - at.top + GAP}px` : undefined,
    };
  });
</script>

<p class="say" aria-live="polite">{copied.shown ? t().copied : ""}</p>
{#if copied.shown && place}
  {#key copied.shown.n}
    <p
      class="copied"
      aria-hidden="true"
      style:inset-inline-start={place.start}
      style:inset-inline-end={place.end}
      style:inset-block-start={place.blockStart}
      style:inset-block-end={place.blockEnd}
      style:animation-duration="{COPIED_MS}ms"
    >
      {t().copied}
    </p>
  {/key}
{/if}

<style>
  /* read by the screen reader, not drawn */
  .say {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    margin: -1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .copied {
    position: fixed;
    z-index: 30;
    margin: 0;
    padding: 0.2em 0.7em;
    font-size: 0.85em;
    white-space: nowrap;
    pointer-events: none;
    color: var(--fg);
    background: var(--surface-2);
    border: 1px solid var(--edge);
    border-radius: 0.7em;
    box-shadow: var(--shadow);
    animation-name: fade;
    animation-timing-function: linear;
    animation-fill-mode: forwards;
  }
  @keyframes fade {
    0%,
    75% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .copied {
      animation: none;
    }
  }
</style>
