import { describe, expect, it } from "vitest";
import notes from "../docs/release-notes.json";
import pkg from "../package.json";
import { compareVersions, notesBetween, parseReleaseNotes, type ReleaseNote } from "./updates";

const note = (version: string): ReleaseNote => ({ version, date: "2026-01-01", title: `t${version}`, sections: [{ title: "Yeni", items: ["x"] }] });

describe("sürüm karşılaştırma", () => {
  it("sayısal karşılaştırır", () => {
    expect(compareVersions("0.1.10", "0.1.9")).toBeGreaterThan(0);
    expect(compareVersions("0.2.0", "0.10.0")).toBeLessThan(0);
    expect(compareVersions("v1.0.0", "1.0")).toBe(0);
  });
  it("yalnızca kurulu sürümden sonraki notları, en yenisi önce verir", () => {
    const all = [note("0.1.0"), note("0.3.0"), note("0.2.0"), note("0.4.0")];
    expect(notesBetween(all, "0.1.0", "0.3.0").map((n) => n.version)).toEqual(["0.3.0", "0.2.0"]);
    expect(notesBetween(all, "0.4.0", "0.4.0")).toEqual([]);
  });
  it("bozuk kayıtları atar", () => {
    expect(parseReleaseNotes({})).toEqual([]);
    expect(parseReleaseNotes([note("1.0.0"), { version: 2 }, null])).toHaveLength(1);
  });
});

describe("docs/release-notes.json", () => {
  it("geçerli ve en yeni kayıt package.json sürümü", () => {
    expect(parseReleaseNotes(notes)).toHaveLength(notes.length);
    expect(notes[0].version).toBe(pkg.version);
  });
  it("sürümler yeniden eskiye sıralı, tekrar yok", () => {
    for (let i = 1; i < notes.length; i++) expect(compareVersions(notes[i - 1].version, notes[i].version)).toBeGreaterThan(0);
  });
});
