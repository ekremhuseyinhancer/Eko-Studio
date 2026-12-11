// "eko-wasm": web derlemesinde wasm-bindgen çıktısı (src/web/pkg), masaüstü
// derlemesinde eko-wasm-stub.ts. Bkz. vite.config.ts → resolve.alias.
declare module "eko-wasm" {
  export class WebEngine {
    constructor();
    call(cmd: string, args: string, body: Uint8Array): Uint8Array;
    free(): void;
  }
  export function compress_rgba(w: number, h: number, rgba: Uint8Array, request_json: string, progress: (fraction: number, message: string) => void): Uint8Array;
  export default function init(opts?: { module_or_path?: unknown }): Promise<unknown>;
}
