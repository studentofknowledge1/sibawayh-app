<script lang="ts">
  // A reference: its book, volume and page; clicking it opens the page in a new tab, the quote
  // highlighted when its place is known; on the fan, `onpick` instead (its page card).
  import type { BookRef, QuotePlace } from "../lib/api";
  import { openPage } from "../lib/tabs.svelte";
  import { named, onLine } from "../lib/text";
  import { t } from "../lib/ui.svelte";

  interface Props {
    book: BookRef;
    pageId: number;
    volume?: string | null;
    page?: string | null;
    at?: QuotePlace;
    onpick?: () => void;
  }
  let { book, pageId, volume, page, at, onpick }: Props = $props();
</script>

<button
  type="button"
  class="ref"
  aria-label={named(book.title, t().page(volume, page))}
  onclick={() => (onpick ? onpick() : openPage(book.name, book.title, pageId, at))}>
  <bdi dir="rtl" lang="ar">{onLine(book.title)}</bdi>
  <bdi>{t().page(volume, page)}</bdi>
</button>
