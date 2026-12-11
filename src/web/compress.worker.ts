// Web sürümü: "Sıkıştırarak kaydet" araması ayrı bir worker'da çalışır.
// İptal, bu worker'ı sonlandırarak yapılır; belge motoru etkilenmez.
import init, { compress_rgba } from "eko-wasm";

const ready = init();

interface Req { w: number; h: number; rgba: Uint8Array; request: string }

self.onmessage = async (ev: MessageEvent<Req>) => {
  const { w, h, rgba, request } = ev.data;
  const post = (m: unknown, t: Transferable[] = []) => (self as unknown as Worker).postMessage(m, t);
  try {
    await ready;
    const out = compress_rgba(w, h, rgba, request, (fraction: number, message: string) => post({ progress: { fraction, message } }));
    post({ data: out }, [out.buffer]);
  } catch (e) {
    post({ error: e instanceof Error ? e.message : String(e) });
  }
};
