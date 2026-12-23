// Mirrors src-tauri/src/models.rs.

export interface Creator {
  family: string;
  given: string;
}

export interface Item {
  id: string;
  itemType: string;
  title: string;
  creators: Creator[];
  year: string;
  venue: string;
  volume: string;
  issue: string;
  pages: string;
  publisher: string;
  doi: string;
  arxivId: string;
  url: string;
  abstract: string;
  citekey: string;
  extra: string;
  starred: boolean;
  readStatus: "unread" | "reading" | "read";
  dateAdded: number;
  dateModified: number;
  tags: string[];
  collections: string[];
  hasPdf: boolean;
}

export interface Collection {
  id: string;
  name: string;
  parentId: string | null;
}

export interface Note {
  id: string;
  itemId: string;
  content: string;
  createdAt: number;
  updatedAt: number;
}

export interface Attachment {
  id: string;
  itemId: string;
  filename: string;
  addedAt: number;
}

export interface Suggestion {
  id: string;
  source: string;
  paper: Item;
  pdfUrl: string;
  published: string;
  matchedKeywords: string[];
  score: number;
  summary: string;
  reason: string;
  status: "new" | "added" | "dismissed";
  fetchedAt: number;
}

export interface BibExport {
  id: string;
  /** null = the whole library. */
  collectionId: string | null;
  path: string;
  lastWritten: number;
}

export interface Journal {
  name: string;
  issn: string;
}

export interface JournalHit extends Journal {
  publisher: string;
}

export type ProviderId = "anthropic" | "openai" | "gemini";

export interface Settings {
  /** A sentence or two about the user's research, given to the AI. */
  researchField: string;
  keywords: string[];
  arxivCategories: string[];
  journals: Journal[];
  /** "" = no AI, keyword matching only. */
  provider: ProviderId | "";
  model: string;
  minRelevance: number;
  lookbackDays: number;
  background: boolean;
  notifySuggestions: boolean;
  /** Local hour (0-23) of the daily paper check. */
  digestHour: number;
  onboarded: boolean;
}

export interface ModelInfo {
  id: string;
  label: string;
}

export interface ModelList {
  models: ModelInfo[];
  defaultModel: string;
}

export type KeyStatus = Record<ProviderId, boolean>;

/** Sync through a shared folder (Dropbox, Google Drive, OneDrive, iCloud Drive). */
export interface SyncStatus {
  /** "" when sync is off. */
  folder: string;
  deviceName: string;
  lastSync: number;
  error: string;
  /** Other computers whose files are in the folder. */
  devices: { name: string; writtenAt: number }[];
  /** ~/Dropbox/Apps/Lectio when a Dropbox folder exists. */
  suggestedFolder: string | null;
}

export interface AppInfo {
  version: string;
  os: "macos" | "linux" | "windows" | string;
  dataDir: string;
  keyDir: string;
  autostart: boolean;
}

/** A newer Lectio on GitHub. */
export interface UpdateInfo {
  version: string;
  pageUrl: string;
  downloadUrl: string;
  kind: "dmg" | "deb" | "rpm" | "AppImage" | "page";
  notes: string;
}

export interface DigestReport {
  checked: number;
  matched: number;
  added: number;
  shown: number;
  errors: string[];
  /** "Claude", "ChatGPT" or "Gemini" when the AI rated the papers. */
  rankedBy: string;
  finishedAt: number;
}

export interface DigestStatus {
  running: boolean;
  lastRun: number | null;
  lastReport: DigestReport | null;
}

export const ITEM_TYPES: Record<string, string> = {
  article: "Journal article",
  inproceedings: "Conference paper",
  misc: "Preprint / other",
  book: "Book",
  incollection: "Book chapter",
  phdthesis: "Thesis",
  techreport: "Report",
};

export function emptyItem(): Item {
  return {
    id: "",
    itemType: "article",
    title: "",
    creators: [],
    year: "",
    venue: "",
    volume: "",
    issue: "",
    pages: "",
    publisher: "",
    doi: "",
    arxivId: "",
    url: "",
    abstract: "",
    citekey: "",
    extra: "",
    starred: false,
    readStatus: "unread",
    dateAdded: 0,
    dateModified: 0,
    tags: [],
    collections: [],
    hasPdf: false,
  };
}
