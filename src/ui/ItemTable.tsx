import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, FileText, Star } from "lucide-react";
import { formatDate, shortAuthors } from "../lib/format";
import type { Item } from "../lib/types";
import { ITEM_DRAG_TYPE } from "./Sidebar";

export type SortKey = "title" | "authors" | "year" | "venue" | "dateAdded";

interface Props {
  items: Item[];
  selected: string[];
  setSelected: (ids: string[]) => void;
  sort: { key: SortKey; desc: boolean };
  setSort: (s: { key: SortKey; desc: boolean }) => void;
  onOpen: (item: Item) => void;
  onToggleStar: (item: Item) => void;
  onDelete: (ids: string[]) => void;
  empty: React.ReactNode;
}

export function sortItems(items: Item[], key: SortKey, desc: boolean): Item[] {
  const val = (it: Item): string | number => {
    switch (key) {
      case "title":
        return it.title.toLowerCase();
      case "authors":
        return (it.creators[0]?.family ?? "").toLowerCase();
      case "year":
        return it.year;
      case "venue":
        return it.venue.toLowerCase();
      case "dateAdded":
        return it.dateAdded;
    }
  };
  const sorted = [...items].sort((a, b) => {
    const x = val(a);
    const y = val(b);
    return x < y ? -1 : x > y ? 1 : 0;
  });
  return desc ? sorted.reverse() : sorted;
}

const COLUMNS: { key: SortKey; label: string; className: string }[] = [
  { key: "title", label: "Title", className: "flex-1 min-w-0" },
  { key: "authors", label: "Authors", className: "w-40" },
  { key: "year", label: "Year", className: "w-14" },
  { key: "venue", label: "Venue", className: "w-48" },
  { key: "dateAdded", label: "Added", className: "w-24" },
];

export function ItemTable(p: Props) {
  const [anchor, setAnchor] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  // Keep the selected row in view when moving with the keyboard.
  useEffect(() => {
    const last = p.selected[p.selected.length - 1];
    // Scroll only the list, and only vertically: scrollIntoView would also scroll the whole
    // window sideways when a row is wider than the list, pushing the sidebar off-screen.
    const list = listRef.current;
    const row = last ? list?.querySelector<HTMLElement>(`[data-id="${last}"]`) : null;
    if (!list || !row) return;
    const top = row.offsetTop; // the list is position:relative, so this is relative to it
    if (top < list.scrollTop) list.scrollTop = top;
    else if (top + row.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = top + row.offsetHeight - list.clientHeight;
  }, [p.selected]);

  const click = (e: React.MouseEvent, it: Item) => {
    if (e.shiftKey && anchor) {
      const ids = p.items.map((i) => i.id);
      const [a, b] = [ids.indexOf(anchor), ids.indexOf(it.id)].sort((x, y) => x - y);
      p.setSelected(ids.slice(a, b + 1));
      return;
    }
    if (e.ctrlKey || e.metaKey) {
      p.setSelected(p.selected.includes(it.id) ? p.selected.filter((x) => x !== it.id) : [...p.selected, it.id]);
    } else {
      p.setSelected([it.id]);
    }
    setAnchor(it.id);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (!p.items.length) return;
    const idx = p.items.findIndex((i) => i.id === p.selected[p.selected.length - 1]);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = Math.min(p.items.length - 1, Math.max(0, idx + (e.key === "ArrowDown" ? 1 : -1)));
      p.setSelected([p.items[next].id]);
      setAnchor(p.items[next].id);
    } else if (e.key === "Escape" && p.selected.length) {
      p.setSelected([]);
    } else if ((e.key === "Delete" || e.key === "Backspace") && p.selected.length) {
      p.onDelete(p.selected);
    } else if (e.key === "Enter" && idx >= 0) {
      p.onOpen(p.items[idx]);
    } else if (e.key === "a" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      p.setSelected(p.items.map((i) => i.id));
    }
  };

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" onKeyDown={onKeyDown} tabIndex={0} aria-label="Library items">
      <div className="flex items-center gap-2 border-b border-line px-3 py-1.5 text-[11px] font-semibold uppercase tracking-wide text-muted">
        <span className="w-5" />
        {COLUMNS.map((c) => (
          <button
            key={c.key}
            className={`${c.className} flex items-center gap-1 text-left uppercase`}
            onClick={() => p.setSort({ key: c.key, desc: p.sort.key === c.key ? !p.sort.desc : c.key === "dateAdded" || c.key === "year" })}
          >
            {c.label}
            {p.sort.key === c.key && (p.sort.desc ? <ArrowDown size={11} /> : <ArrowUp size={11} />)}
          </button>
        ))}
        <span className="w-5" />
      </div>
      <div ref={listRef} className="relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        {p.items.length === 0 && <div className="p-10 text-center text-sm text-muted">{p.empty}</div>}
        {p.items.map((it) => {
          const sel = p.selected.includes(it.id);
          return (
            <div
              key={it.id}
              data-id={it.id}
              draggable
              onDragStart={(e) => {
                const ids = sel ? p.selected : [it.id];
                if (!sel) p.setSelected([it.id]);
                e.dataTransfer.setData(ITEM_DRAG_TYPE, JSON.stringify(ids));
                e.dataTransfer.effectAllowed = "copy";
              }}
              onClick={(e) => click(e, it)}
              onDoubleClick={() => p.onOpen(it)}
              className={`flex cursor-default items-center gap-2 border-b border-line px-3 py-1.5 text-[13px] ${
                sel ? "bg-accent text-white" : "hover:bg-surface-2"
              }`}
            >
              <button
                className="w-5"
                title={it.starred ? "Unstar" : "Star"}
                aria-label={it.starred ? "Unstar" : "Star"}
                onClick={(e) => {
                  e.stopPropagation();
                  p.onToggleStar(it);
                }}
              >
                <Star size={13} className={it.starred ? "fill-amber-400 text-amber-400" : sel ? "text-blue-200" : "text-line"} />
              </button>
              <span className={`min-w-0 flex-1 truncate ${it.readStatus === "unread" ? "font-medium" : ""}`} title={it.title}>
                {it.title || <em className="opacity-60">Untitled</em>}
              </span>
              <span className="w-40 truncate" title={it.creators.map((c) => c.family).join(", ")}>
                {shortAuthors(it.creators)}
              </span>
              <span className="w-14">{it.year}</span>
              <span className={`w-48 truncate ${sel ? "" : "text-muted"}`} title={it.venue}>
                {it.venue || (it.arxivId ? "arXiv" : "")}
              </span>
              <span className={`w-24 text-xs ${sel ? "" : "text-muted"}`}>{formatDate(it.dateAdded)}</span>
              <span className="w-5">{it.hasPdf && <FileText size={13} className={sel ? "" : "text-red-500"} aria-label="Has PDF" />}</span>
            </div>
          );
        })}
      </div>
      <div className="border-t border-line px-3 py-1 text-[11px] text-muted">
        {p.items.length} {p.items.length === 1 ? "item" : "items"}
        {p.selected.length > 1 && ` · ${p.selected.length} selected`}
      </div>
    </div>
  );
}
