import { useState, type ReactNode } from "react";
import {
  ChevronDown,
  ChevronRight,
  Clock,
  Folder,
  FolderPlus,
  Inbox,
  Library,
  Pencil,
  Star,
  Tag,
  Trash2,
  CircleDashed,
  FileQuestion,
} from "lucide-react";
import type { Collection, Item } from "../lib/types";
import logoUrl from "../assets/logo.svg";

export type View =
  | { kind: "inbox" }
  | { kind: "library" }
  | { kind: "unfiled" }
  | { kind: "starred" }
  | { kind: "unread" }
  | { kind: "recent" }
  | { kind: "collection"; id: string }
  | { kind: "tag"; tag: string };

export const ITEM_DRAG_TYPE = "application/x-lectio-items";

export function sameView(a: View, b: View): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "collection" && b.kind === "collection") return a.id === b.id;
  if (a.kind === "tag" && b.kind === "tag") return a.tag === b.tag;
  return true;
}

/** Ids of a collection and all its descendants. */
export function collectionTree(collections: Collection[], id: string): Set<string> {
  const ids = new Set([id]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const c of collections) {
      if (c.parentId && ids.has(c.parentId) && !ids.has(c.id)) {
        ids.add(c.id);
        grew = true;
      }
    }
  }
  return ids;
}

interface Props {
  view: View;
  setView: (v: View) => void;
  items: Item[];
  collections: Collection[];
  inboxCount: number;
  onCreateCollection: (name: string, parentId: string | null) => void;
  onRenameCollection: (id: string, name: string) => void;
  onDeleteCollection: (c: Collection) => void;
  onDropItems: (itemIds: string[], collectionId: string) => void;
  onRenameTag: (from: string, to: string) => void;
}

export function Sidebar(p: Props) {
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [editing, setEditing] = useState<{ id: string | null; parentId: string | null; name: string } | null>(null);
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const [tagEdit, setTagEdit] = useState<{ tag: string; name: string } | null>(null);

  const tagCounts = new Map<string, number>();
  for (const it of p.items) for (const t of it.tags) tagCounts.set(t, (tagCounts.get(t) ?? 0) + 1);
  const tags = [...tagCounts.keys()].sort((a, b) => a.localeCompare(b));
  const weekAgo = Date.now() - 7 * 86400000;

  const commitEdit = () => {
    if (!editing) return;
    const name = editing.name.trim();
    if (name) {
      if (editing.id) p.onRenameCollection(editing.id, name);
      else p.onCreateCollection(name, editing.parentId);
    }
    if (editing.parentId) setExpanded((e) => new Set(e).add(editing.parentId!));
    setEditing(null);
  };

  const editor = (
    <input
      autoFocus
      className="field py-0.5 text-xs"
      value={editing?.name ?? ""}
      onChange={(e) => setEditing((ed) => ed && { ...ed, name: e.target.value })}
      onBlur={commitEdit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commitEdit();
        if (e.key === "Escape") setEditing(null);
      }}
      placeholder="Collection name"
    />
  );

  const renderCollections = (parentId: string | null, depth: number): ReactNode =>
    p.collections
      .filter((c) => c.parentId === parentId)
      .map((c) => {
        const children = p.collections.some((x) => x.parentId === c.id);
        const open = expanded.has(c.id);
        const count = p.items.filter((it) => it.collections.includes(c.id)).length;
        return (
          <div key={c.id}>
            {editing?.id === c.id ? (
              <div style={{ paddingLeft: 8 + depth * 14 }} className="py-0.5 pr-2">
                {editor}
              </div>
            ) : (
              <Row
                depth={depth}
                active={p.view.kind === "collection" && p.view.id === c.id}
                dropping={dropTarget === c.id}
                onClick={() => p.setView({ kind: "collection", id: c.id })}
                onDragOver={(e) => {
                  if (e.dataTransfer.types.includes(ITEM_DRAG_TYPE)) {
                    e.preventDefault();
                    setDropTarget(c.id);
                  }
                }}
                onDragLeave={() => setDropTarget(null)}
                onDrop={(e) => {
                  setDropTarget(null);
                  const ids = JSON.parse(e.dataTransfer.getData(ITEM_DRAG_TYPE) || "[]") as string[];
                  if (ids.length) p.onDropItems(ids, c.id);
                }}
                icon={
                  <span className="flex items-center">
                    <span
                      className="w-3.5"
                      onClick={(e) => {
                        e.stopPropagation();
                        setExpanded((s) => {
                          const n = new Set(s);
                          if (n.has(c.id)) n.delete(c.id);
                          else n.add(c.id);
                          return n;
                        });
                      }}
                    >
                      {children && (open ? <ChevronDown size={12} /> : <ChevronRight size={12} />)}
                    </span>
                    <Folder size={14} />
                  </span>
                }
                label={c.name}
                count={count}
                actions={
                  <>
                    <IconBtn title="New subcollection" onClick={() => setEditing({ id: null, parentId: c.id, name: "" })}>
                      <FolderPlus size={12} />
                    </IconBtn>
                    <IconBtn title="Rename" onClick={() => setEditing({ id: c.id, parentId: c.parentId, name: c.name })}>
                      <Pencil size={12} />
                    </IconBtn>
                    <IconBtn title="Delete collection" onClick={() => p.onDeleteCollection(c)}>
                      <Trash2 size={12} />
                    </IconBtn>
                  </>
                }
              />
            )}
            {(open || editing?.parentId === c.id) && renderCollections(c.id, depth + 1)}
            {editing && !editing.id && editing.parentId === c.id && (
              <div style={{ paddingLeft: 8 + (depth + 1) * 14 }} className="py-0.5 pr-2">
                {editor}
              </div>
            )}
          </div>
        );
      });

  return (
    <nav className="flex h-full w-60 shrink-0 flex-col overflow-y-auto border-r border-line bg-surface py-3 text-[13px]">
      <div className="mb-3 flex items-center gap-2 px-4">
        <img src={logoUrl} alt="" className="h-8 w-8 rounded-[9px] shadow-md" />
        <span className="font-display text-lg font-semibold">Lectio</span>
      </div>
      <Row
        active={p.view.kind === "inbox"}
        onClick={() => p.setView({ kind: "inbox" })}
        icon={<Inbox size={14} />}
        label="Inbox"
        badge={p.inboxCount || undefined}
      />
      <div className="mt-4 px-4 pb-1 section-title">Library</div>
      <Row active={p.view.kind === "library"} onClick={() => p.setView({ kind: "library" })} icon={<Library size={14} />} label="My Library" count={p.items.length} />
      <Row active={p.view.kind === "unread"} onClick={() => p.setView({ kind: "unread" })} icon={<CircleDashed size={14} />} label="Unread" count={p.items.filter((i) => i.readStatus === "unread").length} />
      <Row active={p.view.kind === "starred"} onClick={() => p.setView({ kind: "starred" })} icon={<Star size={14} />} label="Starred" count={p.items.filter((i) => i.starred).length} />
      <Row active={p.view.kind === "recent"} onClick={() => p.setView({ kind: "recent" })} icon={<Clock size={14} />} label="Added this week" count={p.items.filter((i) => i.dateAdded > weekAgo).length} />
      <Row active={p.view.kind === "unfiled"} onClick={() => p.setView({ kind: "unfiled" })} icon={<FileQuestion size={14} />} label="Unfiled" count={p.items.filter((i) => i.collections.length === 0).length} />

      <Section title="Collections" action={<IconBtn title="New collection" onClick={() => setEditing({ id: null, parentId: null, name: "" })}><FolderPlus size={13} /></IconBtn>}>
        {renderCollections(null, 0)}
        {editing && !editing.id && editing.parentId === null && <div className="px-2 py-0.5">{editor}</div>}
        {p.collections.length === 0 && !editing && (
          <p className="px-4 py-1 text-xs text-muted">Group papers by project or chapter. Drag papers onto a collection to file them.</p>
        )}
      </Section>

      <Section title="Tags">
        {tags.map((t) =>
          tagEdit?.tag === t ? (
            <div key={t} className="px-2 py-0.5">
              <input
                autoFocus
                className="field py-0.5 text-xs"
                value={tagEdit.name}
                onChange={(e) => setTagEdit({ tag: t, name: e.target.value })}
                onBlur={() => {
                  if (tagEdit.name.trim() !== t) p.onRenameTag(t, tagEdit.name);
                  setTagEdit(null);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                  if (e.key === "Escape") setTagEdit(null);
                }}
                title="Rename the tag on every item. Clear the name to remove the tag."
              />
            </div>
          ) : (
            <Row
              key={t}
              active={p.view.kind === "tag" && p.view.tag === t}
              onClick={() => p.setView({ kind: "tag", tag: t })}
              icon={<Tag size={13} />}
              label={t}
              count={tagCounts.get(t)}
              actions={
                <IconBtn title="Rename or remove tag" onClick={() => setTagEdit({ tag: t, name: t })}>
                  <Pencil size={12} />
                </IconBtn>
              }
            />
          ),
        )}
        {tags.length === 0 && <p className="px-4 py-1 text-xs text-muted">No tags yet.</p>}
      </Section>
      <div className="mt-auto" />
    </nav>
  );
}

function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <div className="mt-4">
      <div className="section-title flex items-center justify-between px-4 pb-1">
        {title}
        {action}
      </div>
      {children}
    </div>
  );
}

function IconBtn({ title, onClick, children }: { title: string; onClick: () => void; children: ReactNode }) {
  return (
    <button
      title={title}
      aria-label={title}
      className="rounded p-0.5 text-muted hover:bg-surface-2 hover:text-ink"
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
    >
      {children}
    </button>
  );
}

function Row({
  active,
  onClick,
  icon,
  label,
  count,
  badge,
  depth = 0,
  actions,
  dropping,
  ...drag
}: {
  active: boolean;
  onClick: () => void;
  icon: ReactNode;
  label: string;
  count?: number;
  badge?: number;
  depth?: number;
  actions?: ReactNode;
  dropping?: boolean;
  onDragOver?: React.DragEventHandler;
  onDragLeave?: React.DragEventHandler;
  onDrop?: React.DragEventHandler;
}) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onClick}
      onKeyDown={(e) => e.key === "Enter" && onClick()}
      style={{ paddingLeft: 8 + depth * 14 }}
      className={`group mx-2 flex cursor-default items-center gap-2 rounded-lg py-1.5 pr-2 transition-colors ${
        dropping ? "bg-accent-soft ring-2 ring-accent" : active ? "bg-accent-soft font-medium text-accent" : "hover:bg-surface-2"
      }`}
      {...drag}
    >
      <span className={active ? "text-accent" : "text-muted"}>{icon}</span>
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {actions && <span className="hidden items-center group-hover:flex">{actions}</span>}
      {badge ? (
        <span className="rounded-full bg-gradient-to-r from-amber-400 to-orange-500 px-1.5 text-[11px] font-semibold text-white shadow-sm">{badge}</span>
      ) : count !== undefined ? (
        <span className={`text-[11px] ${actions ? "group-hover:hidden" : ""} ${active ? "text-accent" : "text-muted"}`}>{count}</span>
      ) : null}
    </div>
  );
}
