<script lang="ts">
  // A book page in its tab: the quote highlighted at the API's offsets and scrolled into view;
  // previous and next turn the book, the quote still highlighted on each of its pages (a quote over two pages). A
  // selection of the text or the footnotes is copied with the page's citation, by its button or the right click.
  import { tick, untrack } from "svelte";
  import * as api from "../lib/api";
  import { cite } from "../lib/cite";
  import { bookmark, copy, panel } from "../lib/panel.svelte";
  import { showing, type PageTab } from "../lib/tabs.svelte";
  import { cut, lines, onLine } from "../lib/text";
  import { reason, type Said, t } from "../lib/ui.svelte";
  import SelectionMenu from "./SelectionMenu.svelte";

  let { tab }: { tab: PageTab } = $props();

  let shown = $state<api.BookPage>();
  let error = $state<Said>();
  let text: HTMLElement | undefined = $state();
  let body: HTMLElement | undefined = $state();
  let section: HTMLElement | undefined = $state();

  // only what is selected on this page: a selection elsewhere (another tab, the tree) is not this page's quote
  function copySelection(from: Element): void {
    const sel = getSelection();
    const range = sel && sel.rangeCount ? sel.getRangeAt(0) : undefined;
    const quote = range && body?.contains(range.commonAncestorContainer) ? sel!.toString().trim() : "";
    if (!shown || !quote) panel.notice = { key: "nothingSelected" };
    else void copy(cite(t(), quote, [shown]), from);
  }

  /** the last page asked for: a page that comes after a later one was asked (the book turned fast, the tab shown
   * again) is dropped */
  let asked = 0;
  async function go(pageId: number): Promise<void> {
    const mine = ++asked;
    error = undefined;
    try {
      const page = await api.page(tab.book, pageId, tab.at);
      if (mine !== asked) return;
      shown = page;
      showing(tab.id, page.book.title, { id: page.page_id, volume: page.volume, page: page.page, author: page.book.author });
      await tick();
      // the quote brought into view when it is out of it; a page without one is read from its top: the window goes
      // back up only when the page's title is above it (scrolled down in another tab), never past the search bar
      const mark = text?.querySelector("mark");
      const box = mark?.getBoundingClientRect();
      if (mark && box) {
        if (box.top < 0 || box.bottom > innerHeight) mark.scrollIntoView({ block: "center" });
      } else if (section && section.getBoundingClientRect().top < 0) scrollTo({ top: 0 });
    } catch (e) {
      if (mine === asked) error = () => t().error(reason(e));
    }
  }
  // the tab opens on its page, and again each time a reference shows it, with that reference's quote highlighted
  // in view; a tab keeps its component for its life
  $effect(() => {
    void tab.opened;
    untrack(() => void go(tab.page));
  });

  const parts = $derived(shown ? cut(shown.text, shown.highlight) : undefined);
</script>

<section class="page" bind:this={section}>
  {#if shown && parts}
    <header>
      <h2>
        <bdi dir="rtl" lang="ar">{onLine(shown.book.title)}</bdi> — <bdi dir="rtl" lang="ar">{onLine(shown.book.author)}</bdi>
        <bdi class="chip">{t().page(shown.volume, shown.page)}</bdi>
      </h2>
      <nav>
        <button type="button" class="pill" disabled={shown.prev == null} onclick={() => shown?.prev != null && go(shown.prev)}
          >{t().prev}</button
        >
        <button type="button" class="pill" disabled={shown.next == null} onclick={() => shown?.next != null && go(shown.next)}
          >{t().next}</button
        >
        <button
          type="button"
          class="pill"
          onclick={() => shown && bookmark({ kind: "page", book: shown.book.name, page: shown.page_id })}
          >{t().bookmarkPage}</button
        >
        <!-- a press keeps the selection where a click on a button would clear it in some webviews -->
        <button type="button" class="pill" onmousedown={(e) => e.preventDefault()} onclick={(e) => copySelection(e.currentTarget)}
          >{t().copySelection}</button
        >
      </nav>
    </header>
    <div class="pane sheet" bind:this={body}>
      <SelectionMenu source={shown}>
        <div class="text" dir="rtl" lang="ar" bind:this={text}>
          {onLine(lines(parts.before))}{#if parts.mark}<mark>{onLine(lines(parts.mark))}</mark>{/if}{onLine(lines(parts.after))}
        </div>
        {#if shown.footnotes}
          <aside aria-label={t().footnotes} class="footnotes" dir="rtl" lang="ar">{onLine(lines(shown.footnotes))}</aside>
        {/if}
      </SelectionMenu>
    </div>
  {:else if !error}
    <p class="quiet">{t().loading}</p>
  {/if}
  {#if error}<p class="error" role="alert">{error()}</p>{/if}
</section>

<style>
  .page {
    padding-block: 1em;
  }
  /* the title, then its actions in a row right above the page, from its start edge */
  header {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: 0.5em;
    margin-block-end: 0.7em;
  }
  h2 {
    margin: 0;
  }
  h2 {
    font-size: 1.25em;
    font-weight: 600;
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em;
  }
  .sheet {
    max-inline-size: 52em;
    padding: 1.2em 2em;
  }
  .text,
  .footnotes {
    white-space: pre-wrap;
    line-height: 2;
    font-size: 1.25em;
  }
  .footnotes {
    font-size: 1em;
    color: var(--muted);
    border-block-start: 1px solid var(--line);
    margin-block-start: 1em;
    padding-block-start: 0.6em;
  }
</style>
