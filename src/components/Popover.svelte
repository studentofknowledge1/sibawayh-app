<script lang="ts">
  // A top-bar button that folds a list open beneath it (the menu): a disclosure, so it
  // reads and works as one with the keys (Enter or Space opens it, Tab walks its entries, Escape closes it and gives
  // the focus back to the button); a click outside, or the focus leaving it (Tab past its last entry, Shift+Tab before
  // its first), closes it too. `children` gets `close`, for an entry that acts: `close(true)` gives the focus back to
  // the button (the entry goes with the list); an entry opening a panel leaves it to the panel.
  import type { Snippet } from "svelte";

  interface Props {
    /** the button's accessible name, and its title */
    label: string;
    /** its icon (drawn, not named) */
    icon: Snippet;
    children: Snippet<[(refocus?: boolean) => void]>;
    /** called when it opens (a list loaded on demand) */
    onopen?: () => void;
    /** the button, for what takes the focus back to it (a panel opened from the list: panel.svelte.ts) */
    button?: HTMLButtonElement;
  }
  let { label, icon, children, onopen, button = $bindable() }: Props = $props();

  const id = $props.id();
  let open = $state(false);
  let root: HTMLElement | undefined = $state();

  function toggle(): void {
    open = !open;
    if (open) onopen?.();
  }
  function close(refocus = false): void {
    open = false;
    if (refocus) button?.focus();
  }
  // the focus gone elsewhere by the keys; a click elsewhere (no element taking the focus in some webviews) is the
  // pointer's, above
  function leave(e: FocusEvent): void {
    const to = e.relatedTarget as Node | null;
    if (open && to && !root?.contains(to)) close();
  }

  $effect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      if (!root?.contains(e.target as Node)) close();
    };
    const keys = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      close();
      button?.focus();
    };
    document.addEventListener("pointerdown", outside);
    root?.addEventListener("keydown", keys);
    return () => {
      document.removeEventListener("pointerdown", outside);
      root?.removeEventListener("keydown", keys);
    };
  });
</script>

<div class="popover" bind:this={root} onfocusout={leave}>
  <button
    type="button"
    class="pill icon"
    aria-label={label}
    title={label}
    aria-expanded={open}
    aria-controls={id}
    bind:this={button}
    onclick={toggle}>{@render icon()}</button
  >
  <div class="list glass" {id} hidden={!open}>
    {#if open}{@render children(close)}{/if}
  </div>
</div>

<style>
  /* a flex item of the bar, its button as tall as the bar's other pills */
  .popover {
    position: relative;
    display: flex;
  }
  .icon {
    display: inline-flex;
    align-items: center;
    padding-inline: 0.55em;
  }
  .icon :global(svg) {
    width: 1.25em;
    height: 1.25em;
  }
  /* beneath the button, on the end side of the window (both directions: logical properties) */
  .list {
    position: absolute;
    inset-block-start: calc(100% + 0.4em);
    inset-inline-end: 0;
    z-index: 20;
    min-inline-size: 14em;
    max-block-size: min(70vh, 34em);
    overflow-y: auto;
    padding: 0.4em;
    border-radius: 0.9em;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
</style>
