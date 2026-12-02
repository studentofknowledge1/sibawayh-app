<script lang="ts">
  // A meaning shown flat on the card: its text, then each of its references, and a copy with
  // its citation.
  import type { Branch } from "../lib/api";
  import { onLine, place } from "../lib/text";
  import CopyMeaning from "./CopyMeaning.svelte";
  import RefButton from "./RefButton.svelte";

  let { meaning }: { meaning: Branch } = $props();
</script>

<p class="meaning">
  <span dir="rtl" lang="ar">{onLine(meaning.head)}</span>
  <CopyMeaning {meaning} />
  {#each meaning.references as r, i (i)}
    <RefButton
      book={r.quote.book}
      pageId={r.quote.page_id}
      volume={r.quote.volume}
      page={r.quote.page}
      at={place(r.quote)}
    />
  {/each}
</p>
