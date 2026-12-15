import { GlobalWorkerOptions, getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";
import workerUrl from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = workerUrl;



export interface PdfIdentity {
  /** A DOI or arXiv id found on the first pages, ready for lookup. */
  identifier: string | null;
  /** The PDF's own title metadata, if any. */
  title: string;
}

/** Finds a DOI or arXiv id on the first two pages of a PDF. */
export async function identifyPdf(bytes: Uint8Array): Promise<PdfIdentity> {
  const task = getDocument({ data: bytes.slice() });
  const doc = await task.promise;
  try {
    const meta = await doc.getMetadata().catch(() => null);
    const info = (meta?.info ?? {}) as { Title?: string };
    let text = "";
    for (let p = 1; p <= Math.min(2, doc.numPages); p++) {
      const page = await doc.getPage(p);
      const content = await page.getTextContent();
      text += " " + content.items.map((i) => ("str" in i ? i.str : "")).join(" ");
    }
    const arxiv = /arXiv:\s*(\d{4}\.\d{4,5})/i.exec(text)?.[1];
    const doi = /\b(10\.\d{4,9}\/[^\s"<>]+)/.exec(text)?.[1]?.replace(/[.,;)\]]+$/, "");
    return { identifier: doi ?? (arxiv ? `arXiv:${arxiv}` : null), title: (info.Title ?? "").trim() };
  } finally {
    void task.destroy();
  }
}

