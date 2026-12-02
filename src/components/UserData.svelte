<script lang="ts">
  // The export and import of user.db, whole or in part: the parts picked (the translations
  // all or in chosen languages, the bookmarks, the history, the settings) go to the API, which writes the file or
  // reads it; an import shows what the API says it added and skipped, part by part. The translations alone are
  // ticked at first; a file chosen ticks the parts it holds, and no others. An import the API refuses is said in
  // the interface's language, never in the parser's English words.
  import * as api from "../lib/api";
  import { panel } from "../lib/panel.svelte";
  import { load, reason, type Said, t } from "../lib/ui.svelte";

  const PARTS: api.Part[] = ["translations", "bookmarks", "history", "settings"];

  let picked = $state<Record<api.Part, boolean>>({ translations: true, bookmarks: false, history: false, settings: false });
  let langs = $state("");
  // the file chosen to import, read: none until one is chosen, or when it is not JSON, holds none of the parts or is
  // no export of this app
  let data = $state.raw<unknown>();
  let report = $state<api.ImportReport>();
  let error = $state<Said>();

  const parts = (): api.Parts => ({
    translations: picked.translations ? langs.trim() || "all" : null,
    bookmarks: picked.bookmarks,
    history: picked.history,
    settings: picked.settings,
  });
  const none = $derived(!PARTS.some((p) => picked[p]));

  /** Runs an action, its failure said; a request the API refuses (400) said as `refused`, when given. */
  async function run(action: () => Promise<void>, refused?: () => string): Promise<void> {
    error = undefined;
    report = undefined;
    try {
      await action();
    } catch (e) {
      const bad = refused && e instanceof api.ApiError && e.code === "bad_request";
      error = () => t().error(bad ? refused() : reason(e));
    }
  }

  let saved = $state<string>();

  // the file the API wrote: in the app's window, where the user says through the save dialog (null: cancelled); in a
  // browser, as a download
  const save = () =>
    run(async () => {
      saved = undefined;
      if (api.inApp()) {
        saved = (await api.saveExport(parts())) ?? undefined;
        return;
      }
      const exported = await api.exportData(parts());
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([JSON.stringify(exported, null, 2)], { type: "application/json" }));
      a.download = "sibawayh-user-data.json";
      a.click();
      URL.revokeObjectURL(a.href);
    });

  // a file chosen: read, and the parts it holds ticked, no others; one that is not JSON, holds none of the parts, or
  // holds them without being an export of this app (made by hand), ticks none and says so
  const choose = (f: File | undefined) =>
    run(async () => {
      data = undefined;
      if (!f) return;
      for (const p of PARTS) picked[p] = false;
      const file: unknown = JSON.parse(await f.text());
      const held = api.partsHeld(file);
      if (!PARTS.some((p) => held[p])) {
        error = () => t().error(t().nothingToImport);
        return;
      }
      if (!api.exported(file)) {
        error = () => t().error(t().notAnExport);
        return;
      }
      data = file;
      for (const p of PARTS) picked[p] = held[p];
    });

  const upload = () =>
    run(async () => {
      if (data === undefined) return;
      report = await api.importData(parts(), data);
      // imported settings show at once
      if (picked.settings) await load();
      // the open lists and the tree's marks show what came in
      panel.changed++;
    }, () => t().importRefused);
</script>

<form onsubmit={(e) => e.preventDefault()}>
  <fieldset class="pane">
    {#each PARTS as p (p)}
      <label><input type="checkbox" bind:checked={picked[p]} /> {t().parts[p]}</label>
    {/each}
    <label>{t().partLangs} <input bind:value={langs} disabled={!picked.translations} dir="ltr" spellcheck="false" /></label>
  </fieldset>
  <button type="button" class="pill primary" disabled={none} onclick={save}>{t().exportData}</button>
  <label>{t().importFile} <input type="file" accept="application/json,.json" onchange={(e) => choose(e.currentTarget.files?.[0])} /></label>
  <button type="button" class="pill primary" disabled={none || data === undefined} onclick={upload}>{t().importData}</button>
</form>
{#if report}
  <ul class="list" role="status">
    {#each PARTS as p (p)}
      {@const tally = report[p]}
      {#if tally}<li>{t().tally(t().parts[p], tally.added, tally.skipped)}</li>{/if}
    {/each}
  </ul>
{/if}
{#if saved}<p role="status">{t().savedTo}<bdi dir="ltr">{saved}</bdi></p>{/if}
{#if error}<p class="error" role="alert">{error()}</p>{/if}

<style>
  form,
  fieldset {
    display: grid;
    gap: 0.7em;
    justify-items: start;
  }
  fieldset {
    margin: 0;
    justify-self: stretch;
  }
  label {
    display: grid;
    gap: 0.2em;
    justify-self: stretch;
  }
  input:not([type="checkbox"]) {
    min-inline-size: 0;
  }
  label:has(input[type="checkbox"]) {
    display: block;
  }
</style>
