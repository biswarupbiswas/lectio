// Typed wrappers around the Rust commands in src-tauri/src/lib.rs.
import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  Attachment,
  BibExport,
  Collection,
  DigestReport,
  DigestStatus,
  Item,
  JournalHit,
  KeyStatus,
  ModelList,
  Note,
  ProviderId,
  Settings,
  Suggestion,
  SyncStatus,
  UpdateInfo,
} from "./types";

export const api = {
  listItems: () => invoke<Item[]>("list_items"),
  saveItem: (item: Item) => invoke<Item>("save_item", { item }),
  deleteItems: (ids: string[]) => invoke<void>("delete_items", { ids }),
  findDuplicate: (item: Item) => invoke<string | null>("find_duplicate", { item }),
  lookupIdentifier: (input: string) => invoke<Item>("lookup_identifier", { input }),
  importItems: (items: Item[], collectionId?: string | null, tags?: string[]) =>
    invoke<{ added: number; duplicates: number; ids: string[] }>("import_items", {
      items,
      collectionId: collectionId ?? null,
      tags: tags ?? null,
    }),
  exportBibtex: (ids: string[]) => invoke<string>("export_bibtex", { ids }),
  writeTextFile: (path: string, contents: string) => invoke<void>("write_text_file", { path, contents }),
  readTextFile: (path: string) => invoke<string>("read_text_file", { path }),
  readBinaryFile: (path: string) => invoke<ArrayBuffer>("read_binary_file", { path }),

  setTags: (itemId: string, tags: string[]) => invoke<void>("set_tags", { itemId, tags }),
  renameTag: (from: string, to: string) => invoke<void>("rename_tag", { from, to }),
  listCollections: () => invoke<Collection[]>("list_collections"),
  createCollection: (name: string, parentId: string | null) => invoke<Collection>("create_collection", { name, parentId }),
  renameCollection: (id: string, name: string) => invoke<void>("rename_collection", { id, name }),
  deleteCollection: (id: string) => invoke<void>("delete_collection", { id }),
  addToCollection: (itemIds: string[], collectionId: string) => invoke<void>("add_to_collection", { itemIds, collectionId }),
  removeFromCollection: (itemIds: string[], collectionId: string) => invoke<void>("remove_from_collection", { itemIds, collectionId }),

  listNotes: (itemId: string) => invoke<Note[]>("list_notes", { itemId }),
  saveNote: (itemId: string, id: string | null, content: string) => invoke<Note>("save_note", { itemId, id, content }),
  deleteNote: (id: string) => invoke<void>("delete_note", { id }),

  listAttachments: (itemId: string) => invoke<Attachment[]>("list_attachments", { itemId }),
  attachFile: (itemId: string, path: string) => invoke<Attachment>("attach_file", { itemId, path }),
  downloadPdf: (itemId: string, url?: string) => invoke<Attachment>("download_pdf", { itemId, url: url ?? null }),
  /** Opens the PDF in the system's PDF viewer. */
  openAttachment: (id: string) => invoke<void>("open_attachment", { id }),
  revealAttachment: (id: string) => invoke<void>("reveal_attachment", { id }),
  deleteAttachment: (id: string) => invoke<void>("delete_attachment", { id }),

  listSuggestions: (status: "new" | "added" | "dismissed") => invoke<Suggestion[]>("list_suggestions", { status }),
  acceptSuggestion: (id: string, collectionIds: string[], download: boolean) =>
    invoke<{ item: Item; alreadyInLibrary: boolean; pdfError: string | null }>("accept_suggestion", { id, collectionIds, download }),
  dismissSuggestions: (ids: string[]) => invoke<void>("dismiss_suggestions", { ids }),
  restoreSuggestions: (ids: string[]) => invoke<void>("restore_suggestions", { ids }),
  digestStatus: () => invoke<DigestStatus>("digest_status"),
  runDigest: () => invoke<DigestReport>("run_digest"),
  searchJournals: (query: string) => invoke<JournalHit[]>("search_journals", { query }),

  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),

  aiKeyStatus: () => invoke<KeyStatus>("ai_key_status"),
  /** Checks the key by listing its models; saves it only when that works. */
  aiSetKey: (providerId: ProviderId, key: string) => invoke<ModelList>("ai_set_key", { providerId, key }),
  aiListModels: (providerId: ProviderId) => invoke<ModelList>("ai_list_models", { providerId }),
  aiRemoveKey: (providerId: ProviderId) => invoke<void>("ai_remove_key", { providerId }),
  aiTest: (providerId: ProviderId, model: string) => invoke<void>("ai_test", { providerId, model }),

  appInfo: () => invoke<AppInfo>("app_info"),
  openDataDir: () => invoke<void>("open_data_dir"),
  checkUpdate: () => invoke<UpdateInfo | null>("check_update"),
  testNotification: () => invoke<void>("test_notification"),

  listBibExports: () => invoke<BibExport[]>("list_bib_exports"),
  addBibExport: (collectionId: string | null, path: string) => invoke<BibExport>("add_bib_export", { collectionId, path }),
  deleteBibExport: (id: string) => invoke<void>("delete_bib_export", { id }),
  syncStatus: () => invoke<SyncStatus>("sync_status"),
  syncSetFolder: (folder: string | null) => invoke<SyncStatus>("sync_set_folder", { folder }),
  syncNow: () => invoke<SyncStatus>("sync_now"),
  fileIsForeign: (path: string) => invoke<boolean>("file_is_foreign", { path }),
};

/** Error text from a rejected invoke (Rust returns plain strings). */
export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
