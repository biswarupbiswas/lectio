import { useState } from "react";
import { X } from "lucide-react";

/** On/off switch with a title and a line of explanation. */
export function Toggle({ checked, onChange, title, text }: { checked: boolean; onChange: (v: boolean) => void; title: string; text: string }) {
  return (
    <label className="mb-4 flex cursor-pointer items-start gap-3 text-[13px]">
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative mt-0.5 h-5 w-9 shrink-0 rounded-full transition-colors ${checked ? "bg-accent" : "bg-surface-2 ring-1 ring-line"}`}
      >
        <span className={`absolute left-0 top-0.5 h-4 w-4 rounded-full bg-white shadow transition-transform ${checked ? "translate-x-4" : "translate-x-0.5"}`} />
      </button>
      <span>
        <span className="font-medium">{title}</span>
        <span className="mt-0.5 block text-xs text-muted">{text}</span>
      </span>
    </label>
  );
}

/** A list of short values typed one at a time (Enter or comma adds; Backspace removes the last). */
export function ChipInput({ values, onChange, placeholder, mono }: { values: string[]; onChange: (v: string[]) => void; placeholder: string; mono?: boolean }) {
  const [text, setText] = useState("");
  const commit = () => {
    const add = text
      .split(",")
      .map((t) => t.trim())
      .filter((t) => t && !values.includes(t));
    if (add.length) onChange([...values, ...add]);
    setText("");
  };
  return (
    <div className="field flex flex-wrap gap-1.5">
      {values.map((v) => (
        <span key={v} className={`flex items-center gap-1 rounded bg-accent-soft px-1.5 py-0.5 text-xs text-accent ${mono ? "font-mono" : ""}`}>
          {v}
          <button aria-label={`Remove ${v}`} onClick={() => onChange(values.filter((x) => x !== v))}>
            <X size={11} />
          </button>
        </span>
      ))}
      <input
        className="min-w-40 flex-1 bg-transparent text-xs outline-none"
        placeholder={values.length ? "" : placeholder}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === ",") {
            e.preventDefault();
            commit();
          } else if (e.key === "Backspace" && !text && values.length) {
            onChange(values.slice(0, -1));
          }
        }}
        onBlur={commit}
      />
    </div>
  );
}
