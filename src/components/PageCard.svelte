<script lang="ts">
  // A reference's page beside the fan: its book, volume and page, the page's text with the quote
  // highlighted at the API's offsets and scrolled to, a button that opens the page in a new tab (as BookPage), and one
  // that copies the highlighted quote with the page's citation (lib/cite as the other copies).
  import { tick } from "svelte";
  import * as api from "../lib/api";
  import { cite } from "../lib/cite";
  import { copy } from "../lib/panel.svelte";
  import { openPage } from "../lib/tabs.svelte";
  import { cut, lines, onLine } from "../lib/text";
  import { reason, type Said, t } from "../lib/ui.svelte";
  import SelectionMenu from "./SelectionMenu.svelte";

  // `at`: the place to highlight (none: the page without a highlight); `below`: under the fan, a narrow stage having
  // no room beside it (Tree), which may change while the card is open: it moves, not drawn again (focus and scroll kept)
  interface Props {
    quote: api.Quote;
    at?: api.QuotePlace;
    below?: boolean;
    onclose: () => void;
  }
  let { quote, at, below = false, onclose }: Props = $props();
  let card: HTMLElement | undefined = $state();

  let shown = $state<api.BookPage>();
  let error = $state<Said>();
  let text: HTMLElement | undefined = $state();
  let closer: HTMLButtonElement | undefined = $state();

  // the card is keyed by its quote (Tree): the same for the component's life
  async function load(q: api.Quote): Promise<void> {
    try {
      shown = await api.page(q.book.name, q.page_id, at);
      await tick();
      // the card scrolls to the quote, the window only as far as showing it takes: a card reaching under the window's
      // edge keeps its quote in view
      const mark = text?.querySelector("mark");
      if (text && mark) {
        text.scrollTop = mark.offsetTop - text.clientHeight / 2;
        mark.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    } catch (e) {
      error = () => t().error(reason(e));
    }
  }
  const first = () => {
    void load(quote);
    void tick().then(() => closer?.focus({ preventScroll: below }));
  };
  first();
  // under the fan, on opening or when a layout change moves it there (a panel opened beside the stage), the card is
  // brought into the window; the focus stays where it is
  $effect(() => {
    if (below) card?.scrollIntoView({ block: "nearest" });
  });

  const parts = $derived(shown ? cut(shown.text, shown.highlight) : undefined);
</script>

<aside class="page-card" class:below aria-label={quote.book.title} bind:this={card}>
  <header>
    <h3>
      <bdi dir="rtl" lang="ar">{onLine(quote.book.title)}</bdi>
      <bdi>{t().page(shown?.volume ?? quote.volume, shown?.page ?? quote.page)}</bdi>
    </h3>
    <button type="button" class="act" aria-label={t().closeCard} bind:this={closer} onclick={onclose}>×</button>
  </header>
  {#if parts}
    <!-- a selection is copied by the right click, with the page's citation -->
    <SelectionMenu source={shown}>
      <div class="text" dir="rtl" lang="ar" bind:this={text}>
        {onLine(lines(parts.before))}{#if parts.mark}<mark>{onLine(lines(parts.mark))}</mark>{/if}{onLine(lines(parts.after))}
      </div>
    </SelectionMenu>
  {:else if !error}
    <p>{t().loading}</p>
  {/if}
  {#if error}<p class="error" role="alert">{error()}</p>{/if}
  <footer>
    <button type="button" class="tab" onclick={() => openPage(quote.book.name, quote.book.title, quote.page_id, at)}
      >{t().openTab}</button
    >
    <!-- the quote as highlighted on this page: none until the page has come, or where it has no highlight -->
    <button
      type="button"
      class="tab"
      disabled={!shown || !parts?.mark}
      onclick={(e) => shown && parts?.mark && copy(cite(t(), lines(parts.mark), [shown]), e.currentTarget)}>{t().copyQuote}</button
    >
  </footer>
</aside>

<style>
  /* glass, on the far side of the fan, as wide as Tree gives it room (--page-w), as tall as the stage */
  .page-card {
    position: absolute;
    inset-block: 1em;
    inset-inline-end: 1em;
    width: var(--page-w);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 0.8em;
    padding: 1.2em 1.4em;
    border: 1px solid var(--edge);
    border-radius: 1.2em;
    background: linear-gradient(165deg, var(--surface-2), var(--surface));
    box-shadow: var(--shadow);
    backdrop-filter: blur(12px);
    z-index: 2;
  }
  header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: 1em;
  }
  h3 {
    margin: 0;
    font-size: 1.25em;
    line-height: 1.5;
    display: flex;
    flex-direction: column;
    /* each line as wide as its text, at the heading's start: a page of digits only (٥/١٦١٤) is a left-to-right run,
       which, stretched, would sit at the other side */
    align-items: start;
    gap: 0.2em;
  }
  h3 bdi + bdi {
    font-size: 0.65em;
    font-weight: normal;
    color: var(--muted);
  }
  .text {
    position: relative;
    flex: 1;
    overflow-y: auto;
    white-space: pre-wrap;
    line-height: 2;
    font-size: 1.1em;
    padding-inline-end: 0.4em;
    border-block-start: 1px solid var(--line);
    padding-block-start: 0.6em;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5em;
  }
  .tab {
    font: inherit;
    font-size: 0.9em;
    border: 1px solid var(--glow);
    border-radius: 1em;
    background: var(--tag);
    color: var(--branch);
    cursor: pointer;
    padding: 0.3em 1.2em;
  }
  /* under the fan: no taller than leaves the fan's middle (its open card and references) in the window with it */
  .page-card.below {
    position: relative;
    inset: auto;
    width: auto;
    block-size: clamp(16em, calc(100vh - var(--fan-half) - 3em), 30em);
    margin-block-start: 0.8em;
  }
  .tab:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .tab:hover:enabled {
    box-shadow: 0 0 1em -0.2em var(--glow-soft);
  }
</style>
