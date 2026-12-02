<script lang="ts">
  // Stage two: the word is not in the lexicon; its hits in the books, a small tab per book, each hit
  // in its context, the word highlighted. A book's hits load when its tab is first shown; tabs stay mounted.
  import { SvelteMap } from "svelte/reactivity";
  import * as api from "../lib/api";
  import { openPage } from "../lib/tabs.svelte";
  import { lines, named, onLine } from "../lib/text";
  import { reason, type Said, t } from "../lib/ui.svelte";

  let { lookup }: { lookup: api.Lookup } = $props();

  const pages = new SvelteMap<string, api.BookHits>();
  let active = $state("");
  let error = $state<Said>();

  async function more(book: string): Promise<void> {
    const had = pages.get(book);
    error = undefined;
    try {
      const r = await api.hits(book, lookup.query, had ? had.offset + had.limit : 0);
      pages.set(book, had ? { ...r, hits: [...had.hits, ...r.hits] } : r);
    } catch (e) {
      error = () => t().error(reason(e));
    }
  }

  function show(book: string): void {
    active = book;
    if (!pages.has(book)) void more(book);
  }
  // the first book's tab shows (the component lives as long as its lookup)
  const first = () => show(lookup.books[0].book);
  first();
</script>

<section class="stage-two">
  <p class="result">{t().inBooks(lookup.query)}</p>
  <div role="tablist" class="books">
    {#each lookup.books as b (b.book)}
      <button
        type="button"
        class="pill"
        role="tab"
        id="tab-{b.book}"
        aria-selected={active === b.book}
        aria-controls="hits-{b.book}"
        aria-label={named(b.title, t().count.pages(b.pages))}
        onclick={() => show(b.book)}
      >
        <bdi dir="rtl" lang="ar">{onLine(b.title)}</bdi> <small class="quiet">{onLine(t().count.pages(b.pages))}</small>
      </button>
    {/each}
  </div>
  {#each lookup.books as b (b.book)}
    {@const r = pages.get(b.book)}
    <div role="tabpanel" id="hits-{b.book}" aria-labelledby="tab-{b.book}" hidden={active !== b.book}>
      {#if r}
        <ol class="hits list">
          {#each r.hits as h, i (i)}
            <li>
              <p class="context" dir="rtl" lang="ar">{onLine(lines(h.before))}<mark>{onLine(lines(h.text))}</mark>{onLine(lines(h.after))}</p>
              <button
                type="button"
                class="ref"
                aria-label={named(r.book.title, t().page(h.volume, h.page))}
                onclick={() =>
                  openPage(r.book.name, r.book.title, h.page_id, {
                    quote_page: h.page_id,
                    start_b: h.span.start_b,
                    end_page: h.page_id,
                    end_b: h.span.end_b,
                  })}
              >
                <bdi dir="rtl" lang="ar">{onLine(r.book.title)}</bdi> <bdi>{t().page(h.volume, h.page)}</bdi>
              </button>
            </li>
          {/each}
        </ol>
        {#if r.offset + r.limit < r.pages}
          <button type="button" class="pill" onclick={() => more(b.book)}>{t().more}</button>
        {/if}
      {:else}
        <p class="quiet">{t().loading}</p>
      {/if}
    </div>
  {/each}
  {#if error}<p class="error" role="alert">{error()}</p>{/if}
</section>

<style>
  .books {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4em;
    margin-block-end: 0.6em;
  }
  .hits {
    max-inline-size: 52em;
  }
  .hits > li {
    display: block;
    padding: 0.6em 1.1em;
  }
  .context {
    white-space: pre-wrap;
    line-height: 1.9;
    margin-block: 0.2em 0.4em;
  }
</style>
