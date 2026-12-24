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
    provider: "danbooru",
    name: "Danbooru",
    identifierLabel: "Username",
    required: false,
    helpUrl: "https://danbooru.donmai.us/profile",
    helpLabel: "Danbooru profile",
    hint: "Username + API key. Optional — keyless read-only access works.",
  },
  {
    provider: "e621",
    name: "e621",
    identifierLabel: "Username",
    required: false,
    helpUrl: "https://e621.net/users/home",
    helpLabel: "e621 account settings",
    hint: "Username + API key. Optional — keyless access works.",
  },
  {
    provider: "gelbooru",
    name: "Gelbooru",
    identifierLabel: "User ID",
    required: true,
    helpUrl: "https://gelbooru.com/index.php?page=account&s=options",
    helpLabel: "Gelbooru account options",
    hint: "User ID + API key. Required for Gelbooru.",
  },
  {
    provider: "rule34",
    name: "Rule34",
    identifierLabel: "User ID",
    required: true,
    helpUrl: "https://rule34.xxx/index.php?page=account&s=options",
    helpLabel: "Rule34 account options",
    hint: "User ID + API key. Required for Rule34.",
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
