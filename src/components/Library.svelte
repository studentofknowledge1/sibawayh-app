<script lang="ts">
  // The library, a page in its own tab: every book of books.db as the API lists them, in two groups by
  // its kind, each in books.db's order, its heading with its count, each book with its author and the author's
  // year of death; one opens in a tab at its first page, read on with its previous and next (BookPage).
  import * as api from "../lib/api";
  import { openPage } from "../lib/tabs.svelte";
  import { named, onLine } from "../lib/text";
  import { reason, type Said, t } from "../lib/ui.svelte";

  let books = $state<api.LibraryBook[]>();
  let error = $state<Said>();

  async function load(): Promise<void> {
    try {
      books = await api.library();
    } catch (e) {
      error = () => t().error(reason(e));
    }
  }
  void load();

  const ofKinds = (kinds: string[]) => books?.filter((b) => kinds.includes(b.kind)) ?? [];
  const shelves = $derived([
    { label: t().dictionaries, books: ofKinds(["main", "words"]) },
    { label: t().gharibBooks, books: ofKinds(["gharib", "quran-hadith"]) },
  ]);
</script>

<section class="library" aria-label={t().library}>
  <h2>{t().library}</h2>
  {#if error}<p class="error" role="alert">{error()}</p>{/if}
  {#if !books && !error}<p class="quiet">{t().loading}</p>{/if}
  {#each shelves as shelf (shelf.label)}
    {#if shelf.books.length}
      <h3>{shelf.label} <bdi class="quiet">({t().number(shelf.books.length)})</bdi></h3>
      <ul aria-label={shelf.label}>
        {#each shelf.books as b (b.book.name)}
          {@const first = b.first_page}
          {@const died = t().died(b.death)}
          <li>
            <button
              type="button"
              class="book glass"
              disabled={first == null}
              aria-label={named(b.book.title, b.book.author, died)}
              onclick={() => first != null && openPage(b.book.name, b.book.title, first)}
            >
              <span class="title" dir="rtl" lang="ar">{onLine(b.book.title)}</span>
              <!-- the author's name as the db has it, right-to-left in both interfaces; the year in the interface's
                   language and digits -->
              <span class="author"><bdi dir="rtl" lang="ar">{onLine(b.book.author)}</bdi>{died && ` ${died}`}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/each}
</section>

<style>
  .library {
    padding-block: 0.5em 2em;
  }
  h2 {
    margin-block: 0.4em 0.2em;
  }
  h3 {
    margin-block: 1.2em 0.6em;
    color: var(--muted);
    font-weight: 600;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15em, 1fr));
    gap: 0.7em;
  }
  .book {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: 0.3em;
    inline-size: 100%;
    block-size: 100%;
    font: inherit;
    color: inherit;
    text-align: start;
    border-radius: 0.9em;
    padding: 0.8em 1em;
    cursor: pointer;
  }
  .book:hover:enabled,
  .book:focus-visible {
    border-color: var(--glow);
    box-shadow: 0 0 1em -0.3em var(--glow-soft);
  }
  .book:disabled {
    color: var(--grey);
    cursor: default;
  }
  .title {
    font-size: 1.25em;
    color: var(--branch);
  }
  .book:disabled .title {
    color: inherit;
  }
  .author {
    font-size: 0.9em;
    color: var(--muted);
  }
</style>
