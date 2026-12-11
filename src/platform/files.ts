// Web sürümünde dosya seçme ve kaydetme. Dosyalar yalnızca kullanıcının
// seçtiği yere yazılır; hiçbir sunucuya gönderilmez.

export interface SaveKind { description: string; mime: string; ext: string[] }

/** Dosya seçici (gizli <input type="file">). İptalde boş dizi döner. */
export function pickFiles(accept: string, multiple: boolean): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.multiple = multiple;
    input.style.display = "none";
    let done = false;
    const finish = (files: File[]) => {
      if (done) return;
      done = true;
      input.remove();
      resolve(files);
    };
    input.addEventListener("change", () => finish(Array.from(input.files ?? [])));
    input.addEventListener("cancel", () => finish([]));
    document.body.appendChild(input);
    input.click();
  });
}

type Writable = { write(d: BlobPart): Promise<void>; close(): Promise<void> };
type Handle = { name: string; createWritable(): Promise<Writable> };
type SavePicker = (o: { suggestedName: string; types: { description: string; accept: Record<string, string[]> }[] }) => Promise<Handle>;

/** Tarayıcı "Farklı kaydet" penceresini destekliyor mu (Chrome, Edge). */
export const canPickSaveLocation = typeof window !== "undefined" && "showSaveFilePicker" in window;

/** Yalnızca proje dosyaları için: aynı dosyanın üzerine Ctrl+S ile yazabilmek. */
let projectHandle: { docId: string; handle: Handle } | null = null;
export function forgetProjectHandle() { projectHandle = null; }

async function writeHandle(h: Handle, bytes: Uint8Array) {
  const w = await h.createWritable();
  await w.write(bytes as BlobPart);
  await w.close();
}

function download(name: string, bytes: Uint8Array, mime: string) {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: mime }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.style.display = "none";
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

/**
 * Baytları kullanıcının seçtiği dosyaya yazar. Konum seçici yoksa tarayıcının
 * indirme klasörüne indirir. İptalde null döner.
 * `project.reuse`: aynı belge için daha önce seçilen proje dosyasının üzerine yaz.
 */
export async function saveBytes(
  suggestedName: string, bytes: Uint8Array, kind: SaveKind,
  project?: { docId: string; reuse: boolean },
): Promise<{ name: string; downloaded: boolean } | null> {
  if (project?.reuse && projectHandle && projectHandle.docId === project.docId) {
    await writeHandle(projectHandle.handle, bytes);
    return { name: projectHandle.handle.name, downloaded: false };
  }
  if (canPickSaveLocation) {
    try {
      const h = await (window as unknown as { showSaveFilePicker: SavePicker }).showSaveFilePicker({
        suggestedName,
        types: [{ description: kind.description, accept: { [kind.mime]: kind.ext.map((e) => `.${e}`) } }],
      });
      await writeHandle(h, bytes);
      if (project) projectHandle = { docId: project.docId, handle: h };
      return { name: h.name, downloaded: false };
    } catch (e) {
      if ((e as DOMException)?.name === "AbortError") return null;
      throw e;
    }
  }
  download(suggestedName, bytes, kind.mime);
  return { name: suggestedName, downloaded: true };
}

// ---------------------------------------------------------------- kurtarma (IndexedDB)

export interface WebRecovery { docId: string; title: string; originalPath: string | null; savedAtUnix: number }

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const r = indexedDB.open("eko-studio", 1);
    r.onupgradeneeded = () => { r.result.createObjectStore("recovery"); };
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

function tx<T>(mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest): Promise<T> {
  return openDb().then((d) => new Promise<T>((resolve, reject) => {
    const req = f(d.transaction("recovery", mode).objectStore("recovery"));
    req.onsuccess = () => resolve(req.result as T);
    req.onerror = () => reject(req.error);
  }));
}

export async function recoveryPut(meta: WebRecovery, bytes: Uint8Array) {
  await tx("readwrite", (s) => s.put({ meta, bytes }, meta.docId));
}
export async function recoveryList(): Promise<WebRecovery[]> {
  try {
    const all = await tx<{ meta: WebRecovery }[]>("readonly", (s) => s.getAll());
    return all.map((x) => x.meta).sort((a, b) => b.savedAtUnix - a.savedAtUnix);
  } catch {
    return [];
  }
}
export async function recoveryGet(docId: string): Promise<{ meta: WebRecovery; bytes: Uint8Array } | null> {
  return (await tx<{ meta: WebRecovery; bytes: Uint8Array } | undefined>("readonly", (s) => s.get(docId))) ?? null;
}
export async function recoveryDelete(docId: string) {
  try { await tx("readwrite", (s) => s.delete(docId)); } catch { /* yok */ }
}
