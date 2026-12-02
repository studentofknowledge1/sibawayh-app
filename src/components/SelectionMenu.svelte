<script lang="ts">
  // The right click on text selected in a book page: a small menu, copy or copy with the page's
  // citation (lib/cite, as the other copies); the context-menu key and Shift+F10 open it too, Escape closes it.
  import { type Snippet, tick } from "svelte";
  import { type Source, cite } from "../lib/cite";
  import { copy } from "../lib/panel.svelte";
  import { t } from "../lib/ui.svelte";

  interface Props {
    /** the page the text is on, once loaded */
    source: Source | undefined;
    children: Snippet;
  }
  let { source, children }: Props = $props();

  let area: HTMLElement;
  let menu: HTMLElement | undefined = $state();
  /** the selected text, kept while the menu is open; the menu's place from its containing block's start corner */
  let open = $state<{ text: string; inline: number; block: number }>();
  let restore: HTMLElement | null = null;

  /** The text selected in this area, with where it ends on screen; none outside it. */
  function selected(): { text: string; rect: DOMRect } | undefined {
    const sel = getSelection();
    const range = sel && sel.rangeCount ? sel.getRangeAt(0) : undefined;
    const text = range && area.contains(range.commonAncestorContainer) ? sel!.toString().trim() : "";
    return text && range ? { text, rect: range.getBoundingClientRect() } : undefined;
  }

  async function show(text: string, x: number, y: number): Promise<void> {
    restore = document.activeElement as HTMLElement | null;
    const rtl = getComputedStyle(area).direction === "rtl";
    // drawn at its start corner first, to find where its containing block is (a glass card is one: backdrop-filter)
    open = { text, inline: 0, block: 0 };
    await tick();
    const at = menu!.getBoundingClientRect();
    open = { text, inline: rtl ? at.right - x : x - at.left, block: y - at.top };
    menu!.querySelector<HTMLElement>("[role=menuitem]")?.focus();
  }

  function oncontextmenu(e: MouseEvent): void {
    const s = selected();
    if (!s || !source || !area.contains(e.target as Node)) return;
    e.preventDefault();
    void show(s.text, e.clientX, e.clientY);
  }

  // the context-menu key and Shift+F10, where the focus is (the text itself takes none)
  function onkeydown(e: KeyboardEvent): void {
    if (open || !(e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))) return;
    const s = selected();
    if (!s || !source) return;
    e.preventDefault();
    const rtl = getComputedStyle(area).direction === "rtl";
    void show(s.text, rtl ? s.rect.right : s.rect.left, s.rect.bottom);
  }

  function close(): void {
    open = undefined;
    restore?.focus();
    restore = null;
  }

  function pick(cited: boolean, from: Element): void {
    if (!open || !source) return;
    void copy(cited ? cite(t(), open.text, [source]) : open.text, from);
    close();
  }

  // its keys on the menu itself, not delegated: Escape stops here, before the tree's own listener (Tree)
  $effect(() => {
    if (!menu) return;
    const m = menu;
    m.addEventListener("keydown", menuKeys);
    return () => m.removeEventListener("keydown", menuKeys);
  });

  function menuKeys(e: KeyboardEvent): void {
    // the menu's own keys: Escape closes it, not what is under it (the page card, the tree)
    e.stopPropagation();
    const items = [...(menu?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    }
  }
</script>

<svelte:window
  {oncontextmenu}
  {onkeydown}
  onpointerdown={(e) => open && !menu?.contains(e.target as Node) && (open = undefined)}
/>

<div class="area" bind:this={area}>
  {@render children()}
</div>
{#if open}
  <div
    class="menu"
    role="menu"
    tabindex="-1"
    aria-label={t().selectionMenu}
    bind:this={menu}
    style:inset-inline-start="{open.inline}px"
    style:inset-block-start="{open.block}px"
  >
    <!-- a press keeps the selection where a click on a button would clear it in some webviews (as BookPage) -->
    <button type="button" role="menuitem" onmousedown={(e) => e.preventDefault()} onclick={(e) => pick(false, e.currentTarget)}
      >{t().copyPlain}</button
    >
    <button type="button" role="menuitem" onmousedown={(e) => e.preventDefault()} onclick={(e) => pick(true, e.currentTarget)}
      >{t().copyCited}</button
    >
  </div>
{/if}

<style>
  .area {
    display: contents;
  }
  .menu {
    position: fixed;
    z-index: 20;
    display: flex;
    flex-direction: column;
    min-inline-size: 10em;
    padding: 0.3em;
    border: 1px solid var(--edge);
    border-radius: 0.7em;
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  .menu button {
    font: inherit;
    text-align: start;
    border: none;
    border-radius: 0.45em;
    background: none;
    color: inherit;
    padding: 0.35em 0.8em;
    cursor: pointer;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: var(--surface-2);
    outline: 2px solid var(--glow);
    outline-offset: -2px;
  }
</style>
