import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Copy, Download, PartyPopper, X } from "lucide-react";
import type { UpdateInfo } from "../lib/types";

/** How to install the downloaded file, with a command to copy where one is needed. */
function installSteps(kind: UpdateInfo["kind"]): { text: string; command?: string } {
  switch (kind) {
    case "dmg":
      return {
        text: "Quit Lectio from the menu bar, open the downloaded .dmg, drag Lectio to Applications and choose Replace. Then run this once in Terminal, as for the first install:",
        command: "xattr -cr /Applications/Lectio.app",
      };
    case "deb":
      return { text: "Quit Lectio, then install the downloaded file from your Downloads folder:", command: "sudo apt install ~/Downloads/Lectio_amd64.deb" };
    case "rpm":
      return { text: "Quit Lectio, then install the downloaded file from your Downloads folder:", command: "sudo dnf install ~/Downloads/Lectio_x86_64.rpm" };
    case "AppImage":
      return { text: "Quit Lectio and use the new AppImage in place of the old one. Make it executable first:", command: "chmod +x ~/Downloads/Lectio_amd64.AppImage" };
    default:
      return { text: "Download the package for your system from the release page and install it over this one." };
  }
}

/** "Lectio 0.1.2 is available", with Download, What's new and Skip. Your library and settings are kept. */
export function UpdateBanner({ update, current, onSkip, onClose }: { update: UpdateInfo; current: string; onSkip: () => void; onClose: () => void }) {
  const [downloaded, setDownloaded] = useState(false);
  const [copied, setCopied] = useState(false);
  const steps = installSteps(update.kind);
  return (
    <div className="animate-in border-b border-line bg-accent-soft/70 px-4 py-2 text-[13px]" role="status">
      <div className="flex flex-wrap items-center gap-2">
        <PartyPopper size={15} className="text-accent" />
        <span>
          <b>Lectio {update.version}</b> is available <span className="text-muted">(you have {current})</span>.
        </span>
        <span className="flex-1" />
        <button
          className="btn btn-primary py-1"
          onClick={() => {
            void openUrl(update.downloadUrl);
            setDownloaded(true);
          }}
        >
          <Download size={14} /> {update.kind === "page" ? "Open download page" : `Download ${update.kind === "AppImage" ? "AppImage" : `.${update.kind}`}`}
        </button>
        <button className="btn py-1" onClick={() => void openUrl(update.pageUrl)}>
          What's new
        </button>
        <button className="text-xs text-muted hover:text-ink" onClick={onSkip}>
          Skip this version
        </button>
        <button className="text-muted hover:text-ink" aria-label="Close" title="Hide until Lectio restarts" onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      {downloaded && (
        <div className="mt-2 rounded-lg bg-surface px-3 py-2 text-xs">
          <p>{steps.text}</p>
          {steps.command && (
            <div className="mt-1.5 flex items-center gap-2">
              <code className="flex-1 rounded bg-surface-2 px-2 py-1 font-mono">{steps.command}</code>
              <button
                className="btn py-0.5 text-xs"
                onClick={async () => {
                  await navigator.clipboard.writeText(steps.command!);
                  setCopied(true);
                  setTimeout(() => setCopied(false), 1500);
                }}
              >
                {copied ? <Check size={12} /> : <Copy size={12} />} {copied ? "Copied" : "Copy"}
              </button>
            </div>
          )}
          <p className="mt-1.5 text-muted">Your library, settings and API key are kept.</p>
        </div>
      )}
    </div>
  );
}
