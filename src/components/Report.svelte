<script lang="ts">
  // "Report a problem": how to report it, and the trail as the API gives it (`GET /v1/trail`),
  // read when the panel opens, ready to copy. No button opens GitHub.
  import * as api from "../lib/api";
  import { copy } from "../lib/panel.svelte";
  import { reason, type Said, t } from "../lib/ui.svelte";

  let trail = $state<string>();
  let error = $state<Said>();

  async function load(): Promise<void> {
    try {
      trail = JSON.stringify(await api.trail(), null, 2);
    } catch (e) {
      error = () => t().error(reason(e));
    }
  }
  void load();
</script>

<p>{t().reportHow}</p>
<button type="button" class="pill primary" disabled={!trail} onclick={(e) => trail && copy(trail, e.currentTarget)}>{t().copyTrail}</button>
{#if trail}
  <pre class="pane" aria-label={t().trail} dir="ltr" lang="en">{trail}</pre>
{:else if !error}
  <p class="quiet">{t().loading}</p>
{/if}
{#if error}<p class="error" role="alert">{error()}</p>{/if}

<style>
  p {
    line-height: 1.7;
  }
  pre {
    font-size: 0.8em;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    padding: 0.8em 1em;
    max-block-size: 60vh;
    overflow-y: auto;
    box-shadow: none;
  }
</style>
