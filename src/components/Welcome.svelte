<script lang="ts">
  // The welcome of the first run: a few screens, shown while the data is prepared and after it,
  // until the reader closes them; the first opens with the app's name and line and says what it is for.
  import { t } from "../lib/ui.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let at = $state(0);
  const screens = $derived(t().welcome);
  const last = $derived(at === screens.length - 1);
</script>

<section class="welcome pane" aria-labelledby="welcome-title">
  <h2 id="welcome-title">{screens[at].title}</h2>
  {#if screens[at].subtitle}<p class="subtitle">{screens[at].subtitle}</p>{/if}
  {#each screens[at].points as point (point)}<p>{point}</p>{/each}
  <nav aria-label={t().welcomeLabel}>
    <span class="step">{t().welcomeStep(at + 1, screens.length)}</span>
    <button type="button" class="pill" disabled={at === 0} onclick={() => at--}>{t().welcomePrev}</button>
    {#if last}
      <button type="button" class="pill primary" onclick={onclose}>{t().welcomeDone}</button>
    {:else}
      <button type="button" class="pill primary" onclick={() => at++}>{t().welcomeNext}</button>
    {/if}
  </nav>
</section>

<style>
  .welcome {
    max-inline-size: 40em;
    margin-block: 1.5em;
    padding: 1.4em 1.8em;
    border-inline-start: 3px solid var(--glow);
  }
  h2 {
    margin-block-start: 0;
    font-size: 1.4em;
  }
  p {
    line-height: 1.8;
  }
  .subtitle {
    margin-block-start: -0.6em;
    color: var(--muted);
    font-size: 1.1em;
  }
  nav {
    display: flex;
    align-items: center;
    gap: 0.6em;
  }
  .step {
    color: var(--muted);
    margin-inline-end: auto;
  }
</style>
