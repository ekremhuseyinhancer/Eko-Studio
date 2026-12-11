// Masaüstü (Tauri) derlemesinde web motoru yoktur; komutlar Rust'a IPC ile gider.
const missing = () => { throw new Error("Web motoru bu derlemede yok. Web sürümü için: npm run build:web"); };
export default async function init(): Promise<unknown> { return missing(); }
export class WebEngine {
  constructor() { missing(); }
  call(): Uint8Array { return missing(); }
  free() {}
}
export function compress_rgba(): Uint8Array { return missing(); }
