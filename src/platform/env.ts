// Çalışma ortamı: Tauri masaüstü uygulaması mı, tarayıcı (web sürümü) mü?
export const isWeb = typeof window !== "undefined" && !("__TAURI_INTERNALS__" in window);
export const isDesktop = !isWeb;
