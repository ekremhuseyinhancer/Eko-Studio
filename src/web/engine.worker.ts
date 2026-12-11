// Web sürümü: Rust motoru (WebAssembly) bu worker'da çalışır, böylece uzun
// işlemler arayüzü dondurmaz. Mesaj: {id, cmd, args, body} → {id, data|error}.
import init, { WebEngine } from "eko-wasm";

let engine: WebEngine | null = null;
const ready = init().then(() => { engine = new WebEngine(); });

interface Req { id: number; cmd: string; args: string; body: Uint8Array | null }

self.onmessage = async (ev: MessageEvent<Req>) => {
  const { id, cmd, args, body } = ev.data;
  try {
    await ready;
    const out = engine!.call(cmd, args, body ?? new Uint8Array());
    (self as unknown as Worker).postMessage({ id, data: out }, [out.buffer]);
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    (self as unknown as Worker).postMessage({ id, error: msg });
  }
};
