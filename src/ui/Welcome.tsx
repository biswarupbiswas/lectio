import { useState } from "react";
import { ArrowLeft, ArrowRight, Loader2, Sparkles } from "lucide-react";
import { api, errorText } from "../lib/api";
import { providerInfo } from "../lib/providers";
import type { AppInfo, Settings } from "../lib/types";
import logoUrl from "../assets/logo.svg";
import { AiSetup } from "./AiSetup";
import { Toggle } from "./Inputs";
import { InterestsEditor } from "./InterestsEditor";
import { chooseSyncFolder } from "./SyncPanel";

/**
 * First-run setup: 1. the AI provider and its API key, 2. what to look for,
 * 3. background checks. Ends by saving the settings and starting the first check.
 */
export function Welcome({ initial, info, onDone }: { initial: Settings; info: AppInfo | null; onDone: (s: Settings) => void }) {
  const [step, setStep] = useState(0);
  const [s, setS] = useState<Settings>({ ...initial, background: true });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const update = (patch: Partial<Settings>) => setS((x) => ({ ...x, ...patch }));

  const aiReady = !!s.provider && !!s.model;

  // Lectio is already set up on another computer: take its library from the sync folder.
  const [joinNote, setJoinNote] = useState("");
  const join = async () => {
    setError("");
    try {
      const st = await api.syncStatus();
      const folder = await chooseSyncFolder(st.suggestedFolder);
      if (!folder) return;
      setBusy(true);
      await api.syncSetFolder(folder);
      const fresh = await api.getSettings();
      if (fresh.onboarded) {
        // Saving turns on start at login here, as the normal setup does.
        const done = { ...fresh, background: true };
        await api.saveSettings(done);
        onDone(done);
        return;
      }
      setJoinNote("Syncing with this folder now, but no library from another computer is in it yet. If Dropbox is still downloading it, it appears here by itself; otherwise go on with the setup.");
    } catch (e) {
      setError(errorText(e));
    }
    setBusy(false);
  };
  const finish = async () => {
    setBusy(true);
    setError("");
    try {
      const done = { ...s, keywords: s.keywords.map((k) => k.trim()).filter(Boolean), onboarded: true };
      await api.saveSettings(done);
      onDone(done);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  const place = info?.os === "macos" ? "menu bar" : "system tray";
  const steps = ["AI", "Interests", "Daily check"];

  return (
    <div className="flex h-full items-start justify-center overflow-y-auto bg-bg px-6 py-10">
      <div className="w-full max-w-2xl animate-in">
        <div className="mb-6 flex items-center gap-3">
          <img src={logoUrl} alt="" className="h-12 w-12 rounded-[13px] shadow-md" />
          <div>
            <h1 className="font-display text-2xl font-semibold">Welcome to Lectio</h1>
            <p className="text-sm text-muted">New papers in your field every morning, rated and summarised, waiting for you to add the good ones to your library.</p>
          </div>
        </div>

        <ol className="mb-4 flex gap-2 text-xs">
          {steps.map((label, i) => (
            <li key={label} className={`flex items-center gap-1.5 rounded-full px-2.5 py-1 ${i === step ? "bg-accent text-white" : i < step ? "bg-accent-soft text-accent" : "bg-surface-2 text-muted"}`}>
              <span className="font-semibold">{i + 1}</span> {label}
            </li>
          ))}
        </ol>

        <div className="card p-5">
          {step === 0 && (
            <>
              <h2 className="text-base font-semibold">Which AI should read the new papers?</h2>
              <p className="mb-4 mt-1 text-[13px] text-muted">
                Each day the AI reads the titles and abstracts of new papers, rates how relevant each is to you from 0 to 10, and writes a two-sentence summary. You need an API key from one of these
                companies; paste it below and Lectio checks it.
              </p>
              <AiSetup value={{ provider: s.provider, model: s.model }} onChange={(v) => update(v)} />
              {!s.provider && <p className="mt-3 text-xs text-muted">Not sure which? Gemini has a free tier and needs only a Google account. Claude and ChatGPT cost a few cents a day for this.</p>}
            </>
          )}

          {step === 1 && (
            <>
              <h2 className="text-base font-semibold">What should Lectio look for?</h2>
              <p className="mb-3 mt-1 text-[13px] text-muted">Add a few keywords from your research. You can change all of this later in Settings.</p>
              <InterestsEditor value={s} onChange={update} />
            </>
          )}

          {step === 2 && (
            <>
              <h2 className="text-base font-semibold">The daily check</h2>
              <p className="mb-4 mt-1 text-[13px] text-muted">
                Lectio checks for new papers once a day at the hour below. Suggestions wait in the Inbox; nothing is added to your library until you click Add.
              </p>
              <div className="mb-4 flex items-center gap-2 text-[13px]">
                <span>Check every day at</span>
                <select className="field w-auto" value={s.digestHour} onChange={(e) => update({ digestHour: Number(e.target.value) })}>
                  {Array.from({ length: 24 }, (_, h) => (
                    <option key={h} value={h}>
                      {String(h).padStart(2, "0")}:00
                    </option>
                  ))}
                </select>
              </div>
              <Toggle
                checked={s.background}
                onChange={(background) => update({ background })}
                title="Run in the background"
                text={`Lectio starts when you log in and stays in the ${place} when you close its window, so the daily check happens even when you're not using it.`}
              />
              <Toggle
                checked={s.notifySuggestions}
                onChange={(notifySuggestions) => update({ notifySuggestions })}
                title="Notify me about new suggestions"
                text="A desktop notification when the daily check finds papers for you."
              />
              <div className="rounded-xl bg-surface-2 px-3 py-2 text-xs text-muted">
                {aiReady ? (
                  <>
                    Papers will be rated by <b className="text-ink">{providerInfo(s.provider)?.name}</b> ({s.model}).
                  </>
                ) : (
                  <>No AI is set up, so suggestions are found by keyword only, without ratings or summaries. You can add a key later in Settings.</>
                )}{" "}
                Following {s.keywords.length} keyword{s.keywords.length === 1 ? "" : "s"}, {s.arxivCategories.length} arXiv categor{s.arxivCategories.length === 1 ? "y" : "ies"} and {s.journals.length} journal
                {s.journals.length === 1 ? "" : "s"}.
              </div>
            </>
          )}

          {error && <p className="mt-3 text-xs text-red-600">{error}</p>}

          <div className="mt-5 flex items-center gap-2 border-t border-line pt-4">
            {step > 0 && (
              <button className="btn" onClick={() => setStep(step - 1)}>
                <ArrowLeft size={14} /> Back
              </button>
            )}
            <span className="flex-1" />
            {step === 0 && !aiReady && (
              <button className="text-xs text-muted hover:text-ink" onClick={() => { update({ provider: "", model: "" }); setStep(1); }}>
                Continue without AI
              </button>
            )}
            {step === 0 && (
              <button className="btn btn-primary" disabled={!aiReady} onClick={() => setStep(1)}>
                Next <ArrowRight size={14} />
              </button>
            )}
            {step === 1 && (
              <button
                className="btn btn-primary"
                disabled={!s.keywords.length || (!s.arxivCategories.length && !s.journals.length)}
                title={!s.keywords.length ? "Add at least one keyword" : !s.arxivCategories.length && !s.journals.length ? "Follow at least one arXiv category or journal" : undefined}
                onClick={() => setStep(2)}
              >
                Next <ArrowRight size={14} />
              </button>
            )}
            {step === 2 && (
              <button className="btn btn-primary" disabled={busy} onClick={finish}>
                {busy ? <Loader2 size={14} className="animate-spin" /> : <Sparkles size={14} />} Find my first papers
              </button>
            )}
          </div>
        </div>

        {step === 0 && (
          <div className="mt-4 text-center text-xs text-muted">
            Already use Lectio on another computer with Dropbox sync?{" "}
            <button className="text-accent hover:underline" disabled={busy} onClick={join}>
              Use that library
            </button>
            {joinNote && <p className="mt-2">{joinNote}</p>}
          </div>
        )}
      </div>
    </div>
  );
}
