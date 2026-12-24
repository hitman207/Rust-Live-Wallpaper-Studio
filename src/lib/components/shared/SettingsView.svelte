<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../../api";
  import {
    CREDENTIAL_PROVIDERS,
    credentialIdentifier,
    credentialStatusDefaults,
    credentialStatusMap,
    type CredentialProviderDef,
  } from "../../credentials";
  import { store } from "../../store.svelte";
  import type { Appearance } from "../../types";

  let { variant = "embedded" }: { variant?: "embedded" } = $props();

  let credentialStatus = $state<Record<string, boolean>>(credentialStatusDefaults());
  let credentialErrors = $state<Record<string, string | null>>({});
  let credentialBusy = $state<Record<string, "save" | "clear" | null>>({});
  let statusError = $state<string | null>(null);

  async function refreshCredentialStatus() {
    try {
      credentialStatus = credentialStatusMap(await api.getCredentialStatus());
      statusError = null;
    } catch (error) {
      statusError = String(error);
    }
  }

  function isConfigured(provider: string): boolean {
    return credentialStatus[provider] ?? false;
  }

  function isBusy(provider: string): boolean {
    return (credentialBusy[provider] ?? null) !== null;
  }

  async function saveCredentials(def: CredentialProviderDef, form: HTMLFormElement) {
    const provider = def.provider;
    if (credentialBusy[provider]) return;
    const data = new FormData(form);
    const identifier = credentialIdentifier(def, String(data.get("identifier") ?? ""));
    const secret = String(data.get("secret") ?? "");
    credentialBusy[provider] = "save";
    credentialErrors[provider] = null;
    try {
      await api.setProviderCredentials(provider, identifier, secret);
      form.reset();
      await refreshCredentialStatus();
    } catch (error) {
      credentialErrors[provider] = String(error);
    } finally {
      credentialBusy[provider] = null;
    }
  }

  async function clearCredentials(provider: string, form: HTMLFormElement) {
    if (credentialBusy[provider]) return;
    credentialBusy[provider] = "clear";
    credentialErrors[provider] = null;
    try {
      await api.clearProviderCredentials(provider);
      form.reset();
      await refreshCredentialStatus();
    } catch (error) {
      credentialErrors[provider] = String(error);
    } finally {
      credentialBusy[provider] = null;
    }
  }

  onMount(() => {
    void refreshCredentialStatus();
  });
</script>

<div class={variant === "embedded" ? "settings embedded" : "settings"}>
  <section>
    <h2>Appearance</h2>
    <p class="muted">Switch instantly without interrupting live playback.</p>
    <div class="cards">
      {#each [{ id: "darkroom", title: "Darkroom", subtitle: "Dark, focused workspace" }, { id: "moodboard", title: "Moodboard", subtitle: "Warm, editorial canvas" }] as option}
        <button
          class="preview"
          data-appearance={option.id}
          aria-pressed={store.settings.appearance === option.id}
          onclick={() => void store.updateSettings({ appearance: option.id as Appearance })}
        >
          <span class="swatch"></span>
          <strong>{option.title}</strong>
          <span class="muted">{option.subtitle}</span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h2>Live wallpapers</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={store.settings.pauseOnFullscreen}
        onchange={(e) => void store.updateSettings({ pauseOnFullscreen: e.currentTarget.checked })}
      />
      <span>Pause while a full-screen app is open</span>
    </label>
    <label class="switch">
      <input
        type="checkbox"
        checked={store.settings.pauseOnBattery}
        onchange={(e) => void store.updateSettings({ pauseOnBattery: e.currentTarget.checked })}
      />
      <span>Pause on battery</span>
    </label>
    <p class="muted">Changes apply to the running live wallpaper immediately.</p>
  </section>

  <section>
    <h2>NSFW sources</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={store.settings.nsfwEnabled}
        onchange={(e) => void store.updateSettings({ nsfwEnabled: e.currentTarget.checked })}
      />
      <span>Enable adult content sources (18+ only)</span>
    </label>
    <p class="muted">
      Enables explicit NSFW search sources. Off by default. Some sources need API credentials,
      configured below; Danbooru also works keyless.
    </p>
  </section>

  <section>
    <h2>API credentials</h2>
    <p class="muted">
      Keys are stored in Windows Credential Manager and are never shown again. Optional providers
      can be left blank for keyless access.
    </p>
    {#if statusError}
      <p class="error" role="alert">Could not load credential status: {statusError}</p>
    {/if}
    <div class="credentials">
      {#each CREDENTIAL_PROVIDERS as def (def.provider)}
        <form
          class="credential"
          onsubmit={(event) => {
            event.preventDefault();
            void saveCredentials(def, event.currentTarget);
          }}
        >
          <div class="credential-head">
            <strong>{def.name}</strong>
            <span class={{ status: true, configured: isConfigured(def.provider) }}>
              {isConfigured(def.provider) ? "Configured" : "Not configured"}
            </span>
          </div>
          <p class="muted">{def.hint}</p>
          <div class="fields">
            {#if def.identifierLabel}
              <label class="field">
                <span>{def.identifierLabel}</span>
                <input
                  name="identifier"
                  type="text"
                  autocomplete="off"
                  spellcheck="false"
                  disabled={isBusy(def.provider)}
                />
              </label>
            {/if}
            <label class="field">
              <span>API key</span>
              <input
                name="secret"
                type="password"
                autocomplete="new-password"
                spellcheck="false"
                disabled={isBusy(def.provider)}
              />
            </label>
          </div>
          <div class="actions">
            <button
              class="btn"
              type="submit"
              aria-label={`Save ${def.name} credentials`}
              disabled={isBusy(def.provider)}
            >
              {credentialBusy[def.provider] === "save" ? "Saving…" : "Save"}
            </button>
            {#if isConfigured(def.provider)}
              <button
                class="btn"
                type="button"
                aria-label={`Clear ${def.name} credentials`}
                disabled={isBusy(def.provider)}
                onclick={(event) => {
                  const form = event.currentTarget.form;
                  if (form) void clearCredentials(def.provider, form);
                }}
              >
                {credentialBusy[def.provider] === "clear" ? "Clearing…" : "Clear credentials"}
              </button>
            {/if}
            <button type="button" class="link" onclick={() => void store.openExternal(def.helpUrl)}>
              {def.helpLabel}
            </button>
          </div>
          {#if credentialErrors[def.provider]}
            <p class="error" role="alert">{credentialErrors[def.provider]}</p>
          {/if}
        </form>
      {/each}
    </div>
  </section>

  <section>
    <h2>Library</h2>
    <div class="path">{store.appInfo?.libraryRoot ?? "—"}</div>
    <button class="btn" onclick={() => void store.openLibraryFolder()}>Open folder</button>
    <div class="path muted">Database: {store.appInfo?.dbPath ?? "—"}</div>
    <p class="muted">Files you import are copied into this folder. Originals are never changed.</p>
  </section>

  <section>
    <h2>About</h2>
    <p>Version {store.appInfo?.version ?? "0.1.0"}</p>
    <p class="muted">
      Wallpapers from Wallhaven and Wikimedia Commons keep their source and license information.
    </p>
  </section>
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 20px 24px;
    max-width: 760px;
  }
  section {
    border-bottom: 1px solid var(--border, #262c35);
    padding-bottom: 18px;
  }
  h2 {
    margin: 0 0 8px;
    font: 500 16px var(--font-display, sans-serif);
  }
  .muted {
    color: var(--text-muted, #8d97a5);
    font-size: 12px;
  }
  .cards {
    display: flex;
    gap: 12px;
    margin-top: 12px;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 200px;
    padding: 12px;
    text-align: left;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    cursor: pointer;
  }
  .preview[aria-pressed="true"] {
    border-color: var(--accent, #e6b450);
  }
  .swatch {
    height: 44px;
    border-radius: 6px;
    background: linear-gradient(135deg, #0e1013, #2b313b);
  }
  .preview[data-appearance="moodboard"] .swatch {
    background: linear-gradient(135deg, #f4efe6, #d9c9b2);
  }
  .switch {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
    font-size: 13px;
  }
  .path {
    font: 12px var(--font-mono, monospace);
    margin: 6px 0;
  }
  .btn {
    padding: 6px 12px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    cursor: pointer;
  }
  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .credentials {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 12px;
  }
  .credential {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 8px);
    background: var(--surface-2, #1c2027);
  }
  .credential-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .credential .muted {
    margin: 0;
  }
  .status {
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--border, #262c35);
    font: 600 10px var(--font-mono, monospace);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted, #8d97a5);
  }
  .status.configured {
    border-color: var(--success, #62c08a);
    color: var(--success, #62c08a);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 8px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-muted, #8d97a5);
  }
  .field input {
    padding: 6px 8px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface, #15181d);
    color: var(--text, #e8ebef);
    font: 13px var(--font-mono, monospace);
  }
  .field input:disabled {
    opacity: 0.6;
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent, #e6b450);
    font-size: 12px;
    text-decoration: underline;
    cursor: pointer;
  }
  .error {
    margin: 4px 0 0;
    color: var(--danger, #e5665c);
    font-size: 12px;
  }
</style>
