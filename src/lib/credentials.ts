import type { CredentialStatus } from "./types";

export interface CredentialProviderDef {
  provider: string;
  name: string;
  identifierLabel: string | null;
  required: boolean;
  helpUrl: string;
  helpLabel: string;
  hint: string;
}

export const CREDENTIAL_PROVIDERS: CredentialProviderDef[] = [
  {
    provider: "wallhaven",
    name: "Wallhaven",
    identifierLabel: null,
    required: false,
    helpUrl: "https://wallhaven.cc/settings/account",
    helpLabel: "Wallhaven account settings",
    hint: "API key only. Optional — keyless SFW search still works; a key authenticates Wallhaven requests.",
  },
  {
    provider: "unsplash",
    name: "Unsplash",
    identifierLabel: null,
    required: true,
    helpUrl: "https://unsplash.com/developers",
    helpLabel: "Unsplash developers",
    hint: "API key only. Required for Unsplash.",
  },
  {
    provider: "pixabay",
    name: "Pixabay",
    identifierLabel: null,
    required: true,
    helpUrl: "https://pixabay.com/api/docs/",
    helpLabel: "Pixabay API docs",
    hint: "API key only. Required for Pixabay.",
  },
  {
    provider: "danbooru",
    name: "Danbooru",
    identifierLabel: "Username",
    required: true,
    helpUrl: "https://danbooru.donmai.us/profile",
    helpLabel: "Danbooru profile",
    hint: "Username + API key. Required for Danbooru. NSFW sources also need the 18+ toggle enabled.",
  },
  {
    provider: "e621",
    name: "e621",
    identifierLabel: "Username",
    required: true,
    helpUrl: "https://e621.net/users/home",
    helpLabel: "e621 account settings",
    hint: "Username + API key. Required for e621. NSFW sources also need the 18+ toggle enabled.",
  },
  {
    provider: "yandere",
    name: "yande.re",
    identifierLabel: "Username",
    required: true,
    helpUrl: "https://yande.re/user/home",
    helpLabel: "yande.re account settings",
    hint: "Username + API key. Required for yande.re. NSFW sources also need the 18+ toggle enabled.",
  },
  {
    provider: "gelbooru",
    name: "Gelbooru",
    identifierLabel: "User ID",
    required: true,
    helpUrl: "https://gelbooru.com/index.php?page=account&s=options",
    helpLabel: "Gelbooru account options",
    hint: "User ID + API key. Required for Gelbooru. NSFW sources also need the 18+ toggle enabled.",
  },
  {
    provider: "rule34",
    name: "Rule34",
    identifierLabel: "User ID",
    required: true,
    helpUrl: "https://rule34.xxx/index.php?page=account&s=options",
    helpLabel: "Rule34 account options",
    hint: "User ID + API key. Required for Rule34. NSFW sources also need the 18+ toggle enabled.",
  },
];

export const credentialStatusDefaults = (): Record<string, boolean> =>
  Object.fromEntries(CREDENTIAL_PROVIDERS.map((def) => [def.provider, false]));

export function credentialStatusMap(statuses: CredentialStatus[]): Record<string, boolean> {
  const map = credentialStatusDefaults();
  for (const status of statuses) {
    if (status.provider in map) map[status.provider] = status.configured;
  }
  return map;
}

export function credentialIdentifier(
  def: CredentialProviderDef,
  value: string,
): string {
  return def.identifierLabel ? value.trim() : "";
}
