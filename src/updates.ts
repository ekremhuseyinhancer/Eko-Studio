// Uygulama içi güncelleme (yalnızca masaüstü). Uygulama açılışta yeni sürüm olup olmadığına
// bakar; kullanıcı "Güncelle"ye basmadan hiçbir şey indirilmez.
import type { Update } from "@tauri-apps/plugin-updater";

export const SITE_URL = "https://ekremhuseyinhancer.github.io/Eko-Studio/";
export const RELEASE_NOTES_URL = `${SITE_URL}release-notes.json`;
export const RELEASE_NOTES_PAGE = `${SITE_URL}yama-notlari.html`;

export type ReleaseNote = {
  version: string;
  date: string;
  title: string;
  sections: { title: string; items: string[] }[];
};

/** Noktalı sürümleri sayısal karşılaştırır (0.1.10 > 0.1.9). */
export function compareVersions(a: string, b: string): number {
  const pa = a.replace(/^v/, "").split(".").map((x) => parseInt(x, 10) || 0);
  const pb = b.replace(/^v/, "").split(".").map((x) => parseInt(x, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d) return d;
  }
  return 0;
}

/** `current`ten sonraki, `target` dahil tüm sürümlerin notları; en yenisi önce. */
export function notesBetween(notes: ReleaseNote[], current: string, target: string): ReleaseNote[] {
  return notes
    .filter((n) => compareVersions(n.version, current) > 0 && compareVersions(n.version, target) <= 0)
    .sort((a, b) => compareVersions(b.version, a.version));
}

/** release-notes.json biçimini doğrular; bozuk kayıtları atar. */
export function parseReleaseNotes(data: unknown): ReleaseNote[] {
  if (!Array.isArray(data)) return [];
  return data.filter(
    (n): n is ReleaseNote =>
      !!n && typeof n.version === "string" && typeof n.title === "string" && typeof n.date === "string" &&
      Array.isArray(n.sections) &&
      n.sections.every((s: unknown) => !!s && typeof (s as { title?: unknown }).title === "string" && Array.isArray((s as { items?: unknown }).items)),
  );
}

/**
 * Yeni sürüm arar. Microsoft Store kurulumunda (Store günceller), çevrimdışıyken veya
 * uygulama güncelse null döner. Kendi başına hiçbir şey indirmez.
 */
export async function findUpdate(): Promise<Update | null> {
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    if (!(await invoke<boolean>("can_self_update"))) return null;
    const { check } = await import("@tauri-apps/plugin-updater");
    return await check({ timeout: 15000 });
  } catch {
    return null;
  }
}

export async function fetchReleaseNotes(): Promise<ReleaseNote[]> {
  try {
    const r = await fetch(RELEASE_NOTES_URL, { cache: "no-store" });
    if (!r.ok) return [];
    return parseReleaseNotes(await r.json());
  } catch {
    return [];
  }
}

/** Kullanıcının onayladığı güncellemeyi indirip kurar; ilerleme 0–1 (bilinmiyorsa null). */
export async function installUpdate(update: Update, progress: (fraction: number | null) => void): Promise<void> {
  let total = 0;
  let received = 0;
  await update.downloadAndInstall((ev) => {
    if (ev.event === "Started") {
      total = ev.data.contentLength ?? 0;
      progress(total ? 0 : null);
    } else if (ev.event === "Progress") {
      received += ev.data.chunkLength;
      progress(total ? Math.min(received / total, 1) : null);
    } else progress(1);
  });
  // Windows kurulum sırasında uygulamayı kapatır; diğerlerinde yeni sürümü başlat.
  const { relaunch } = await import("@tauri-apps/plugin-process");
  await relaunch();
}
