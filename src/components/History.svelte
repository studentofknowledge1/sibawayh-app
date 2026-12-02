<script lang="ts">
  // The history: the lookups as the API lists them, the latest first; picking one looks it up
  // again; "clear" empties it (and only it).
  import * as api from "../lib/api";
  import { listed } from "../lib/panel.svelte";
  import { t } from "../lib/ui.svelte";

  let { onsearch }: { onsearch: (q: string) => void } = $props();

  const { s, run, watch } = listed(api.history);
  watch();
</script>

{#if s.list}
  {@const list = s.list}
  {#if list.length}
    <ul class="list">
      {#each list as h (h.query)}
        <li><button type="button" class="ref" onclick={() => onsearch(h.query)}><bdi dir="rtl" lang="ar">{h.query}</bdi></button></li>
      {/each}
    </ul>
    <button type="button" class="pill" onclick={() => run(api.clearHistory)}>{t().clearHistory}</button>
  {:else}
    <p class="quiet">{t().noHistory}</p>
  {/if}
{/if}
{#if s.error}<p class="error" role="alert">{s.error()}</p>{/if}
