import type { ProviderId } from "./types";

export interface ProviderInfo {
  id: ProviderId;
  /** The product name people know. */
  name: string;
  company: string;
  /** Where to create an API key. */
  keyUrl: string;
  keyHint: string;
  /** What a key usually starts with, to catch pasting the wrong thing. */
  prefix: string;
  /** Short help shown under the key field. */
  note: string;
}

export const PROVIDERS: ProviderInfo[] = [
  {
    id: "anthropic",
    name: "Claude",
    company: "Anthropic",
    keyUrl: "https://console.anthropic.com/settings/keys",
    keyHint: "sk-ant-…",
    prefix: "sk-ant-",
    note: "Create a key in the Claude Console under API keys. API use is billed separately from a Claude.ai subscription.",
  },
  {
    id: "openai",
    name: "ChatGPT",
    company: "OpenAI",
    keyUrl: "https://platform.openai.com/api-keys",
    keyHint: "sk-…",
    prefix: "sk-",
    note: "Create a key on the OpenAI platform. API use is billed separately from a ChatGPT Plus subscription.",
  },
  {
    id: "gemini",
    name: "Gemini",
    company: "Google",
    keyUrl: "https://aistudio.google.com/app/apikey",
    keyHint: "AIza…",
    prefix: "AIza",
    note: "Create a key in Google AI Studio. Gemini has a free tier, so this can cost nothing.",
  },
];

export function providerInfo(id: string): ProviderInfo | undefined {
  return PROVIDERS.find((p) => p.id === id);
}

/** A warning when a pasted key doesn't look like one for this provider (still allowed). */
export function keyWarning(id: ProviderId, key: string): string {
  const k = key.trim();
  if (!k) return "";
  if (/\s/.test(k)) return "The key contains spaces. Copy it again in one piece.";
  const p = providerInfo(id)!;
  if (!k.startsWith(p.prefix)) {
    const other = PROVIDERS.find((x) => x.id !== id && k.startsWith(x.prefix) && x.prefix.length > 3);
    return other ? `This looks like a ${other.name} key, not a ${p.name} key.` : `${p.name} keys usually start with ${p.keyHint}.`;
  }
  return "";
}
