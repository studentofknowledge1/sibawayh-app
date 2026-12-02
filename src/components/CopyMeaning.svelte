<script lang="ts">
  // Copies a meaning with its citation: its text, then the book, volume and page of each of its references.
  import type { Branch } from "../lib/api";
  import { cite } from "../lib/cite";
  import { copy } from "../lib/panel.svelte";
  import { t } from "../lib/ui.svelte";

  let { meaning }: { meaning: Branch } = $props();
</script>

<button
  type="button"
  class="act"
  aria-label={t().copyMeaning(meaning.head)}
  title={t().copyMeaning(meaning.head)}
  onclick={(e) => copy(cite(t(), meaning.head, meaning.references.map((r) => r.quote)), e.currentTarget)}>⧉</button
>
