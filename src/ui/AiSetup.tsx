import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, CheckCircle2, ExternalLink, KeyRound, Loader2 } from "lucide-react";
import { api, errorText } from "../lib/api";
import { PROVIDERS, keyWarning, providerInfo } from "../lib/providers";
import type { KeyStatus, ModelInfo, ProviderId } from "../lib/types";

export interface AiChoice {
  provider: ProviderId | "";
  model: string;
}

/**
 * Pick Claude, ChatGPT or Gemini, paste an API key (checked by listing the
 * models it can use, then saved), and choose the model. Used on the welcome
 * screen and in Settings.
 */
export function AiSetup({ value, onChange }: { value: AiChoice; onChange: (v: AiChoice) => void }) {
  const [keys, setKeys] = useState<KeyStatus | null>(null);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState<"" | "save" | "models" | "test">("");
  const [error, setError] = useState("");
  const [tested, setTested] = useState(false);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [replacing, setReplacing] = useState(false);

  const provider = value.provider;
  const info = provider ? providerInfo(provider) : undefined;
  const hasKey = !!(provider && keys?.[provider]);

  useEffect(() => {
    void api.aiKeyStatus().then(setKeys);
  }, []);

  // Load the model list for a provider that already has a key.
  useEffect(() => {
    setModels([]);
    setError("");
    setTested(false);
    setKey("");
    setReplacing(false);
    if (!provider || !keys?.[provider]) return;
    setBusy("models");
    api
      .aiListModels(provider)
      .then((list) => {
        setModels(list.models);
        if (!value.model || !list.models.some((m) => m.id === value.model)) onChange({ provider, model: list.defaultModel });
      })
      .catch((e) => setError(errorText(e)))
      .finally(() => setBusy(""));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [provider, keys]);

  const saveKey = async () => {
    if (!provider) return;
    setBusy("save");
    setError("");
    try {
      const list = await api.aiSetKey(provider, key);
      setKeys(await api.aiKeyStatus());
      setModels(list.models);
      setKey("");
      setReplacing(false);
      onChange({ provider, model: list.defaultModel });
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy("");
    }
  };

  const test = async () => {
    if (!provider || !value.model) return;
    setBusy("test");
    setError("");
    setTested(false);
    try {
      await api.aiTest(provider, value.model);
      setTested(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy("");
    }
  };

  const warning = provider ? keyWarning(provider, key) : "";
  // Keep the chosen model in the list even if the provider no longer lists it.
  const options = value.model && !models.some((m) => m.id === value.model) ? [{ id: value.model, label: value.model }, ...models] : models;

  return (
    <div>
      <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="AI provider">
        {PROVIDERS.map((p) => {
          const active = provider === p.id;
          return (
            <button
              key={p.id}
              role="radio"
              aria-checked={active}
              onClick={() => onChange({ provider: p.id, model: "" })}
              className={`card flex flex-col items-start gap-0.5 px-3 py-2.5 text-left transition ${active ? "ring-2 ring-accent" : "hover:bg-surface-2"}`}
            >
              <span className="flex w-full items-center gap-1.5 text-sm font-semibold">
                {p.name}
                {keys?.[p.id] && <CheckCircle2 size={13} className="ml-auto text-green-600" aria-label="Key saved" />}
              </span>
              <span className="flex w-full items-center gap-1.5 text-[11px] text-muted">
                {p.company}
                <span className={`ml-auto rounded-full px-1.5 py-px text-[10px] font-medium ${p.price === "Paid" ? "bg-surface-2" : "bg-green-100 text-green-800 dark:bg-green-950 dark:text-green-300"}`}>{p.price}</span>
              </span>
            </button>
          );
        })}
      </div>

      {info && provider && (
        <div className="mt-4">
          {hasKey && !replacing ? (
            <div className="flex items-center gap-2 text-[13px]">
              <KeyRound size={14} className="text-green-600" />
              <span className="flex-1">Your {info.name} API key is saved.</span>
              <button className="text-xs text-accent" onClick={() => setReplacing(true)}>
                Use another key
              </button>
              <button
                className="text-xs text-red-600"
                onClick={async () => {
                  await api.aiRemoveKey(provider);
                  setKeys(await api.aiKeyStatus());
                  onChange({ provider, model: "" });
                }}
              >
                Remove
              </button>
            </div>
          ) : (
            <>
              <div className="mb-3 rounded-xl bg-accent-soft/60 px-3.5 py-3 text-[13px]">
                <div className="mb-1.5 font-medium">Get your {info.name} API key</div>
                <ol className="list-decimal space-y-0.5 pl-5">
                  <li>
                    Open{" "}
                    <button className="inline-flex items-center gap-1 font-medium text-accent underline underline-offset-2" onClick={() => void openUrl(info.keyUrl)}>
                      {info.keyUrl.replace(/^https:\/\//, "")} <ExternalLink size={12} />
                    </button>
                  </li>
                  {info.steps.map((step) => (
                    <li key={step}>{step}</li>
                  ))}
                  <li>Paste the key below and click Check and save.</li>
                </ol>
              </div>
              <label className="mb-1 block text-xs font-medium" htmlFor="ai-key">
                {info.name} API key
              </label>
              <div className="flex gap-2">
                <input
                  id="ai-key"
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  className="field font-mono"
                  placeholder={info.keyHint}
                  value={key}
                  onChange={(e) => setKey(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && key.trim() && void saveKey()}
                />
                <button className="btn btn-primary" disabled={!key.trim() || busy === "save"} onClick={saveKey}>
                  {busy === "save" && <Loader2 size={14} className="animate-spin" />} Check and save
                </button>
              </div>
              {warning && <p className="mt-1 text-xs text-amber-700 dark:text-amber-400">{warning}</p>}
              <p className="mt-1.5 text-xs text-muted">{info.note} The key is saved on this computer only, in a file only you can read, and is sent only to {info.company}.</p>
            </>
          )}

          {hasKey && (
            <div className="mt-3">
              <label className="mb-1 block text-xs font-medium" htmlFor="ai-model">
                Model
              </label>
              <div className="flex gap-2">
                <select
                  id="ai-model"
                  className="field"
                  value={value.model}
                  disabled={busy === "models"}
                  onChange={(e) => {
                    setTested(false);
                    onChange({ provider, model: e.target.value });
                  }}
                >
                  {busy === "models" && <option>Loading models…</option>}
                  {options.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.label === m.id ? m.id : `${m.label} (${m.id})`}
                    </option>
                  ))}
                </select>
                <button className="btn" disabled={!value.model || busy === "test"} onClick={test} title="Rate one made-up paper to check that everything works">
                  {busy === "test" ? <Loader2 size={14} className="animate-spin" /> : tested ? <CheckCircle2 size={14} className="text-green-600" /> : null}
                  {tested ? "Works" : "Test"}
                </button>
              </div>
              <p className="mt-1 text-xs text-muted">
                {provider === "anthropic"
                  ? "Claude Opus is the best judge of relevance; Sonnet and Haiku cost less."
                  : provider === "openai"
                    ? "A mini model is plenty for rating abstracts and costs little; larger models judge a bit better."
                    : "A Flash model is plenty for rating abstracts and is fast; Pro models judge a bit better."}{" "}
                A daily check sends the titles and abstracts of new papers, usually a few dozen.
              </p>
            </div>
          )}
        </div>
      )}

      {error && (
        <div className="mt-3 flex gap-2 rounded-lg bg-red-50 px-3 py-2 text-xs text-red-800 dark:bg-red-950/50 dark:text-red-200" role="alert">
          <AlertTriangle size={14} className="shrink-0" />
          <span>{error}</span>
        </div>
      )}
    </div>
  );
}
