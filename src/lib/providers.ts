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
  /** What to do on the key page, in order. */
  steps: string[];
  /** "Free tier" or "Paid", shown on the provider's card. */
  price: string;
}

export const PROVIDERS: ProviderInfo[] = [
  {
    id: "anthropic",
    name: "Claude",
    company: "Anthropic",
    keyUrl: "https://console.anthropic.com/settings/keys",
    keyHint: "sk-ant-…",
    prefix: "sk-ant-",
    note: "API use is billed separately from a Claude.ai subscription.",
    steps: ["Sign in or make an account.", "Click Create Key, give it any name, and copy the key.", "Add a few dollars of credit under Billing if you haven't already."],
    price: "Paid",
  },
  {
    id: "openai",
    name: "ChatGPT",
    company: "OpenAI",
    keyUrl: "https://platform.openai.com/api-keys",
    keyHint: "sk-…",
    prefix: "sk-",
    note: "API use is billed separately from a ChatGPT Plus subscription.",
    steps: ["Sign in with your OpenAI or ChatGPT account.", "Click Create new secret key and copy the key.", "Add a few dollars of credit under Billing if you haven't already."],
    price: "Paid",
  },
  {
    id: "gemini",
    name: "Gemini",
    company: "Google",
    keyUrl: "https://aistudio.google.com/app/apikey",
    keyHint: "AIza…",
    prefix: "AIza",
    note: "Gemini has a free tier, so this can cost nothing.",
    steps: ["Sign in with your Google account.", "Click Create API key and copy the key.", "No card is needed for the free tier."],
    price: "Free tier",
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
