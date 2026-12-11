// Komut taşıyıcı: masaüstünde Tauri IPC, web'de WebAssembly worker'ı.
// Komut adları ve argümanları iki ortamda aynıdır.
import { invoke as tauriInvoke, type InvokeOptions } from "@tauri-apps/api/core";
import { isWeb } from "./env";

let worker: Worker | null = null;
let seq = 0;
const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: unknown) => void; bin: boolean }>();

function engine(): Worker {
  if (!worker) {
    worker = new Worker(new URL("../web/engine.worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = (ev: MessageEvent<{ id: number; data?: Uint8Array; error?: string }>) => {
      const p = pending.get(ev.data.id);
      if (!p) return;
      pending.delete(ev.data.id);
      if (ev.data.error !== undefined) { p.reject(ev.data.error); return; }
      const d = ev.data.data!;
      if (d[0] === 1) {
        // ham ikili yanıt: masaüstündeki tauri::ipc::Response gibi ArrayBuffer
        p.resolve(d.buffer.slice(d.byteOffset + 1, d.byteOffset + d.byteLength));
      } else {
        const text = new TextDecoder().decode(d.subarray(1));
        p.resolve(text ? JSON.parse(text) : null);
      }
    };
    worker.onerror = (e) => {
      for (const p of pending.values()) p.reject(`Motor hatası: ${e.message}`);
      pending.clear();
    };
  }
  return worker;
}

/** Web motoruna komut gönderir; `body` dosya baytları gibi ham veridir. */
export function webCall<T>(cmd: string, args: Record<string, unknown> = {}, body?: Uint8Array): Promise<T> {
  const w = engine();
  const id = ++seq;
  return new Promise<T>((resolve, reject) => {
    pending.set(id, { resolve: resolve as (v: unknown) => void, reject, bin: false });
    w.postMessage({ id, cmd, args: JSON.stringify(args), body: body ?? null });
  });
}

export function invoke<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, opts?: InvokeOptions): Promise<T> {
  if (!isWeb) return tauriInvoke<T>(cmd, args as never, opts);
  if (args instanceof Uint8Array) return webCall<T>(cmd, {}, args);
  return webCall<T>(cmd, args ?? {});
}

// ---------------------------------------------------------------- sıkıştırma (web)

export interface WebCompressResult<R> { report: R; bytes: Uint8Array }

let compressWorker: Worker | null = null;

/** Ayrı worker'da sıkıştırır; `cancelWebCompress` worker'ı sonlandırır. */
export function webCompress<R>(
  w: number, h: number, rgba: Uint8Array, request: unknown,
  onProgress: (fraction: number, message: string) => void,
): Promise<WebCompressResult<R>> {
  cancelWebCompress();
  const wk = new Worker(new URL("../web/compress.worker.ts", import.meta.url), { type: "module" });
  compressWorker = wk;
  return new Promise((resolve, reject) => {
    wk.onmessage = (ev: MessageEvent<{ progress?: { fraction: number; message: string }; data?: Uint8Array; error?: string }>) => {
      const m = ev.data;
      if (m.progress) { onProgress(m.progress.fraction, m.progress.message); return; }
      wk.terminate();
      if (compressWorker === wk) compressWorker = null;
      if (m.error !== undefined) { reject(m.error); return; }
      const d = m.data!;
      const n = new DataView(d.buffer, d.byteOffset).getUint32(0, true);
      const report = JSON.parse(new TextDecoder().decode(d.subarray(4, 4 + n))) as R;
      resolve({ report, bytes: d.slice(4 + n) });
    };
    wk.onerror = (e) => { wk.terminate(); reject(`Sıkıştırma hatası: ${e.message}`); };
    (wk as Worker & { _reject?: (e: unknown) => void })._reject = reject;
    wk.postMessage({ w, h, rgba, request: JSON.stringify(request) }, [rgba.buffer]);
  });
}

export function cancelWebCompress() {
  const wk = compressWorker as (Worker & { _reject?: (e: unknown) => void }) | null;
  if (!wk) return;
  compressWorker = null;
  wk.terminate();
  wk._reject?.("Sıkıştırma iptal edildi.");
}
