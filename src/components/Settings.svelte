<script lang="ts">
  // The settings, and the loopback API's switch and port: each change
  // is kept in user.db (`POST /v1/settings`) and shown as the API answers it; a change the API refuses is said, and the
  // field shows the setting as it stays. A number out of its bounds is said in the field's place, and not sent.
  import * as api from "../lib/api";
  import type { Interface } from "../lib/api";
  import { change, FONTS, loopback, PORT, reason, type Said, serve, SIZE, t, ui, within } from "../lib/ui.svelte";

  let error = $state<Said>();
  /** a number field's value out of its bounds, said under it */
  let sizeError = $state<Said>();
  let portError = $state<Said>();

  async function set<K extends keyof Interface>(key: K, value: Interface[K], field: HTMLSelectElement | HTMLInputElement) {
    error = undefined;
    try {
      await change({ [key]: value });
    } catch (e) {
      error = () => t().settingsError(reason(e));
      field.value = String(ui[key]);
    }
  }

  // the preferred translation language: one of the languages of the user's translations, or none
  let langs = $state<string[]>([]);
  async function languages(): Promise<void> {
    try {
      langs = [...new Set((await api.translations()).map((tr) => tr.lang))].sort();
    } catch (e) {
      error = () => t().error(reason(e));
    }
  }
  void languages();
  const choices = $derived(
    ui.translation_language && !langs.includes(ui.translation_language) ? [ui.translation_language, ...langs] : langs,
  );

  // a size that is not a whole number of 12 to 32 (an emptied field, 20.5, 40) is not sent: it is said, and the field
  // shows the size as it stays
  function size(field: HTMLInputElement): void {
    sizeError = undefined;
    if (within(field.valueAsNumber, SIZE)) return void set("font_size", field.valueAsNumber, field);
    sizeError = () => t().fontSizeRange(SIZE.min, SIZE.max);
    field.value = String(ui.font_size);
  }

  // the loopback server starts, stops or moves at once; a port it cannot take (in use) is the API's 409, said as
  // such in the interface's language
  async function server(c: Partial<api.Loopback>, field: HTMLInputElement): Promise<void> {
    error = undefined;
    const taken = c.port ?? loopback.port;
    try {
      await serve(c);
    } catch (e) {
      const busy = e instanceof api.ApiError && e.code === "conflict";
      error = () => t().settingsError(busy ? t().portInUse(taken) : reason(e));
    }
    if (field.type === "checkbox") field.checked = loopback.enabled;
    else field.value = String(loopback.port);
  }
  function port(field: HTMLInputElement): void {
    portError = undefined;
    if (within(field.valueAsNumber, PORT)) return void server({ port: field.valueAsNumber }, field);
    portError = () => t().portRange;
    field.value = String(loopback.port);
  }
</script>

<form class="settings" onsubmit={(e) => e.preventDefault()}>
  <label
    >{t().languageSetting}
    <select value={ui.language} onchange={(e) => set("language", e.currentTarget.value as Interface["language"], e.currentTarget)}>
      <option value="ar" lang="ar" dir="rtl">{t().languages.ar}</option>
      <option value="en" lang="en" dir="ltr">{t().languages.en}</option>
    </select>
  </label>
  <label
    >{t().font}
    <select value={ui.font} onchange={(e) => set("font", e.currentTarget.value as Interface["font"], e.currentTarget)}>
      {#each FONTS as f (f)}<option value={f}>{f}</option>{/each}
    </select>
  </label>
  <label
    >{t().fontSize}
    <input
      type="number"
      min={SIZE.min}
      max={SIZE.max}
      step="1"
      value={ui.font_size}
      aria-invalid={!!sizeError}
      aria-describedby="font-size-error"
      onchange={(e) => size(e.currentTarget)}
    />
  </label>
  <!-- out of the label: its name stays the field's -->
  <span id="font-size-error" class="error" role="alert">{sizeError?.()}</span>
  <label
    >{t().view}
    <select value={ui.view} onchange={(e) => set("view", e.currentTarget.value as Interface["view"], e.currentTarget)}>
      <option value="simple">{t().views.simple}</option>
      <option value="advanced">{t().views.advanced}</option>
    </select>
  </label>
  <label
    >{t().translationLanguage}
    <select
      value={ui.translation_language}
      onchange={(e) => set("translation_language", e.currentTarget.value, e.currentTarget)}
    >
      <option value="">{t().noTranslationLanguage}</option>
      {#each choices as l (l)}<option value={l} lang={l}>{l}</option>{/each}
    </select>
  </label>
  <fieldset>
    <legend>{t().loopback}</legend>
    <label class="switch"
      ><input type="checkbox" checked={loopback.enabled} onchange={(e) => server({ enabled: e.currentTarget.checked }, e.currentTarget)} />
      {t().loopbackOn}</label
    >
    <label
      >{t().loopbackPort}
      <input
        type="number"
        min={PORT.min}
        max={PORT.max}
        step="1"
        dir="ltr"
        value={loopback.port}
        aria-invalid={!!portError}
        aria-describedby="port-error"
        onchange={(e) => port(e.currentTarget)}
      />
    </label>
    <span id="port-error" class="error" role="alert">{portError?.()}</span>
    {#if loopback.enabled}<p class="quiet">{t().loopbackAt(loopback.port)}</p>{/if}
  </fieldset>
</form>
{#if error}<p class="error" role="alert">{error()}</p>{/if}

<style>
  .settings {
    display: grid;
    gap: 0.9em;
  }
  label {
    display: grid;
    gap: 0.3em;
    color: var(--muted);
    font-size: 0.9em;
  }
  select,
  input {
    color: var(--fg);
    font-size: 1.1em;
  }
  .error:empty {
    display: none;
  }
  fieldset {
    display: grid;
    gap: 0.6em;
    margin: 0;
    padding: 0.6em 0.8em 0.8em;
    border: 1px solid var(--line);
    border-radius: 0.8em;
  }
  legend {
    color: var(--muted);
    font-size: 0.9em;
    padding-inline: 0.3em;
  }
  .switch {
    display: flex;
    align-items: center;
    gap: 0.5em;
    color: var(--fg);
  }
  .switch input {
    margin: 0;
  }
</style>
