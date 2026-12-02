<script lang="ts">
  // The bookmarks: items and words by UUID, pages by book and page, as the API lists them; each
  // opens what it marks, one the lexicon no longer has is listed as such; each can be removed.
  import * as api from "../lib/api";
  import { openPage } from "../lib/tabs.svelte";
  import { listed, panel } from "../lib/panel.svelte";
  import { firstWords, numbered, onLine } from "../lib/text";
  import { t } from "../lib/ui.svelte";

  let { onopen }: { onopen: (target: api.Target) => void } = $props();

  /** A bookmark, with its page's first words when another page is named alike: the same title, volume and page (as
   * الصحاح 1/308 twice; four books are titled غريب الحديث). */
  type Listed = api.Bookmark & { words?: string };
  const place = (b: api.Bookmark): string | undefined =>
    b.mark.kind === "page" && b.place ? `${b.place.book.title} ${b.place.volume}/${b.place.page}` : undefined;
  async function bookmarks(): Promise<Listed[]> {
    const list = await api.bookmarks();
    const places = list.map(place);
    return Promise.all(
      list.map(async (b, i): Promise<Listed> => {
        const at = places[i];
        if (b.mark.kind !== "page" || !at || places.indexOf(at) === places.lastIndexOf(at)) return b;
        return { ...b, words: firstWords((await api.page(b.mark.book, b.mark.page)).text) };
      }),
    );
  }

  const { s, run, watch } = listed(bookmarks);
  watch();

  // a page is named by its book, volume and page as books.db has them, and its first words when another is named
  // so; one books.db no longer has, by its key
  function name(b: Listed): string {
    if (b.mark.kind !== "page") return b.label ?? "";
    const p = b.place;
    const at = p ? t().citation(p.book.title, t().page(p.volume, p.page)) : t().pageMark(b.mark.book, b.mark.page);
    return b.words ? `${at} «${b.words}…»` : at;
  }
  // and one still named as one before it (pages whose first words are alike too), its ordinal
  const names = $derived(numbered((s.list ?? []).map(name), t().number));
  const go = (b: api.Bookmark) =>
    b.mark.kind === "page" ? openPage(b.mark.book, b.place?.book.title ?? b.mark.book, b.mark.page) : onopen(b.mark);
</script>

{#if s.list}
  {@const list = s.list}
  {#if list.length}
    <ul class="list">
      {#each list as b, i (JSON.stringify(b.mark))}
        <li>
          {#snippet label()}
            {#if b.mark.kind === "page" && !b.place}<bdi>{names[i]}</bdi>{:else}<bdi dir="rtl" lang="ar">{onLine(names[i])}</bdi>{/if}
          {/snippet}
          {#if b.found}
            <button type="button" class="ref" aria-label={names[i]} onclick={() => go(b)}>{@render label()}</button>
          {:else}
            <!-- a page is in books.db, an item or a word in lexicon.db -->
            {@render label()} <span class="flag">({b.mark.kind === "page" ? t().goneBook : t().gone})</span>
          {/if}
          <button type="button" class="act" aria-label={t().remove(names[i])} onclick={() => run(() => api.deleteBookmark(b.mark).then(() => void panel.changed++))}
            >×</button
          >
        </li>
      {/each}
    </ul>
  {:else}
    <p class="quiet">{t().noBookmarks}</p>
  {/if}
{/if}
{#if s.error}<p class="error" role="alert">{s.error()}</p>{/if}
