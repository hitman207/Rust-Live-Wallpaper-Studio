<script lang="ts">
  import { onMount } from "svelte";
  import {
    CREDENTIAL_PROVIDERS,
    credentialIdentifier,
    type CredentialProviderDef,
  } from "../../credentials";
  import { formatReleaseNotes } from "../../releaseNotes";
  import { store } from "../../store.svelte";
  import { ACCENTS, LAYOUTS, THEMES, accentFor, themeFor } from "../../themes";
  import type { Accent } from "../../types";

  let { variant = "embedded" }: { variant?: "embedded" } = $props();

  const activeAccent = $derived(
    store.settings.accent ?? themeFor(store.settings.appearance).defaultAccent,
  );
  const accentSwatch = (id: Accent) => accentFor(id).swatch;

  const update = $derived(store.updateCheck);
  const updateReleased = $derived(formatReleaseDate(update?.publishedAt ?? null));
  const updateNotes = $derived(formatReleaseNotes(update?.notes));

  let credentialErrors = $state<Record<string, string | null>>({});
  let credentialBusy = $state<Record<string, "save" | "clear" | null>>({});

  const NSFW_PROVIDERS = new Set(["danbooru", "e621", "yandere", "gelbooru", "rule34"]);

  function isNsfw(provider: string): boolean {
    return NSFW_PROVIDERS.has(provider);
  }

  function isConfigured(provider: string): boolean {
    return store.credentialStatus[provider] ?? false;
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
      await store.saveCredentials(provider, identifier, secret);
      form.reset();
    } catch (error) {
      credentialErrors[provider] = String(error);
    } finally {
      credentialBusy[provider] = null;
    }
  }

  function formatReleaseDate(value: string | null): string | null {
    if (!value) return null;
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return null;
    return date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  async function clearCredentials(provider: string, form: HTMLFormElement) {
    if (credentialBusy[provider]) return;
    credentialBusy[provider] = "clear";
    credentialErrors[provider] = null;
    try {
      await store.clearCredentials(provider);
      form.reset();
    } catch (error) {
      credentialErrors[provider] = String(error);
    } finally {
      credentialBusy[provider] = null;
    }
  }

  onMount(() => {
    void store.refreshCredentialStatus();
  });
</script>

<div class={variant === "embedded" ? "settings embedded" : "settings"}>
  <section>
    <h2>Appearance</h2>
    <p class="muted">Switch instantly without interrupting live playback.</p>
    <div class="cards" role="group" aria-label="Theme">
      {#each THEMES as theme (theme.id)}
        <button
          class="preview"
          data-appearance={theme.id}
          aria-pressed={store.settings.appearance === theme.id}
          onclick={() => void store.updateSettings({ appearance: theme.id })}
        >
          <span class="swatch" style:background={theme.swatch}>
            <span class="swatch-dot" style:background={accentSwatch(theme.defaultAccent)}></span>
          </span>
          <strong>{theme.title}</strong>
          <span class="muted">{theme.subtitle}</span>
        </button>
      {/each}
    </div>
    <div class="option-row">
      <span class="label">ACCENT COLOUR</span>
      <div class="accents" role="group" aria-label="Accent colour">
        {#each ACCENTS as accent (accent.id)}
          <button
            class="accent"
            aria-pressed={activeAccent === accent.id}
            title={accent.name}
            onclick={() => void store.updateSettings({ accent: accent.id })}
          >
            <span class="accent-swatch" style:background={accent.swatch}></span>
            <span>{accent.name}</span>
          </button>
        {/each}
      </div>
    </div>
    <div class="option-row">
      <span class="label">UI LAYOUT</span>
      <div class="cards layout-cards" role="group" aria-label="UI layout">
        {#each LAYOUTS as layout (layout.id)}
          <button
            class="preview"
            data-layout={layout.id}
            aria-pressed={store.settings.layout === layout.id}
            onclick={() => void store.updateSettings({ layout: layout.id })}
          >
            <strong>{layout.title}</strong>
            <span class="muted">{layout.subtitle}</span>
          </button>
        {/each}
      </div>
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
    <h2>Startup</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={store.settings.launchOnStartup}
        onchange={(e) => void store.updateSettings({ launchOnStartup: e.currentTarget.checked })}
      />
      <span>Start automatically when the computer starts</span>
    </label>
    <p class="muted">Opens in the system tray when you sign in to Windows.</p>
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
      Enabling requires the 18+ toggle AND saved API credentials for each NSFW source shown in
      Discover. Off by default.
    </p>
  </section>

  <section>
    <h2>API credentials</h2>
    <p class="muted">
      Keys are stored in Windows Credential Manager and are never shown again. Required keys are
      needed to enable their source (Unsplash, Pixabay, and all NSFW sources); Wallhaven's key is
      optional and keyless SFW search still works.
    </p>
    {#if store.credentialStatusError}
      <p class="error" role="alert">Could not load credential status: {store.credentialStatusError}</p>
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
            <div class="badges">
              {#if isNsfw(def.provider)}
                <span class="status nsfw">18+</span>
              {/if}
              <span class="status">{def.required ? "Required" : "Optional"}</span>
              <span class={{ status: true, configured: isConfigured(def.provider) }}>
                {isConfigured(def.provider) ? "Configured" : "Not configured"}
              </span>
            </div>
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
      Wallpapers from Wallhaven, Wikimedia Commons, NASA, Cleveland Museum of Art, Unsplash, and
      Pixabay keep their source and license information. Downloaded NSFW items also keep their
      origin.
    </p>
    <div class="updates">
      <div class="updates-head">
        <div class="updates-intro">
          <span class="label">Updates</span>
          <p class="muted">Check GitHub for the latest release.</p>
        </div>
        <button
          class="btn check"
          type="button"
          aria-disabled={store.updateCheckBusy}
          onclick={() => void store.checkForUpdate()}
        >
          {#if store.updateCheckBusy}
            <span class="spinner" aria-hidden="true"></span>
            Checking…
          {:else}
            Check for updates
          {/if}
        </button>
      </div>
      <div class="update-status" aria-live="polite">
        {#if store.updateCheckError}
          <p class="error update-error">{store.updateCheckError}</p>
        {:else if update}
          {#if update.available}
            <div class="update-available">
              <span class="label available-label">Update available</span>
              <strong class="update-title">Version {update.latestVersion} is ready</strong>
              <p class="update-meta">
                You have v{update.currentVersion}{#if updateReleased} · Released {updateReleased}{/if}
              </p>
              {#if updateNotes}
                <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable notes need keyboard focus) -->
                <div class="release-notes" tabindex="0" role="region" aria-label="Release notes">
                  {updateNotes}
                </div>
              {/if}
              <div class="update-actions">
                <button
                  class="btn primary"
                  type="button"
                  onclick={() => void store.openExternal(update.url)}
                >
                  Download update
                </button>
                <span class="muted">Opens the GitHub release page in your browser.</span>
              </div>
            </div>
          {:else}
            <p class="up-to-date">
              <span aria-hidden="true">✓</span>
              You're up to date — v{update.latestVersion} is the latest version.
            </p>
          {/if}
        {/if}
      </div>
    </div>
  </section>
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 20px 24px;
    max-width: 760px;
    margin: 0 auto;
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
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 10px;
    margin-top: 12px;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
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
  .preview strong {
    font-size: 13px;
  }
  .preview .muted {
    font-size: 11px;
  }
  .swatch {
    position: relative;
    height: 44px;
    margin-bottom: 4px;
    border-radius: 6px;
    border: 1px solid rgb(128 128 128 / 0.25);
  }
  .swatch-dot {
    position: absolute;
    right: 8px;
    bottom: 8px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid rgb(255 255 255 / 0.55);
  }
  .option-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 14px;
  }
  .layout-cards {
    margin-top: 0;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .label {
    font: 600 10px/1 var(--font-mono, monospace);
    letter-spacing: 0.12em;
    color: var(--text-muted, #8d97a5);
  }
  .accents {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .accent {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px 4px 5px;
    border-radius: 999px;
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font-size: 12px;
    cursor: pointer;
  }
  .accent[aria-pressed="true"] {
    border-color: var(--accent, #e6b450);
    box-shadow: inset 0 0 0 1px var(--accent, #e6b450);
  }
  .accent-swatch {
    width: 16px;
    height: 16px;
    border-radius: 50%;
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
  .badges {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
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
  .status.nsfw {
    border-color: var(--danger, #e5665c);
    color: var(--danger, #e5665c);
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
  .updates {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 16px;
    padding: 12px;
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 8px);
    background: var(--surface-2, #1c2027);
  }
  .updates-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 12px;
  }
  .updates-intro {
    flex: 1 1 200px;
    min-width: 0;
  }
  .updates-intro .label {
    text-transform: uppercase;
    color: var(--text, #e8ebef);
  }
  .updates-intro .muted {
    margin: 4px 0 0;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    font-size: 12px;
    white-space: nowrap;
  }
  .spinner {
    width: 12px;
    height: 12px;
    border: 2px solid currentColor;
    border-top-color: transparent;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .update-status:not(:has(*)) {
    display: none;
  }
  .check[aria-disabled="true"] {
    opacity: 0.6;
    cursor: default;
  }
  .update-error {
    margin: 0;
  }
  .up-to-date {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--success, #62c08a);
    font-size: 12px;
    font-weight: 500;
  }
  .update-available {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid color-mix(in srgb, var(--accent, #e6b450) 60%, var(--border, #262c35));
    border-radius: var(--radius, 8px);
    background: var(--surface, #15181d);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent, #e6b450) 9%, var(--surface, #15181d)),
      var(--surface, #15181d)
    );
    box-shadow: 0 12px 30px -22px var(--accent, #e6b450);
  }
  .available-label {
    color: var(--accent, #e6b450);
  }
  .update-title {
    font: 600 15px/1.3 var(--font-display, sans-serif);
    overflow-wrap: anywhere;
  }
  .update-meta {
    margin: 0;
    color: var(--text-muted, #8d97a5);
    font-size: 12px;
  }
  .release-notes {
    max-height: 160px;
    overflow-y: auto;
    padding: 10px 12px;
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 8px);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font-size: 12px;
    line-height: 1.55;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  .update-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .update-actions .muted {
    margin: 0;
  }
  .btn.primary {
    border-color: var(--accent, #e6b450);
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-weight: 600;
  }
  .btn.primary:hover:not(:disabled) {
    filter: brightness(1.06);
  }
  .btn:focus-visible,
  .link:focus-visible,
  .release-notes:focus-visible {
    outline: 2px solid var(--accent, #e6b450);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 1.6s;
    }
  }
</style>
