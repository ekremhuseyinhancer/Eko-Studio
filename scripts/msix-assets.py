"""Microsoft Store (MSIX) görsel varlıklarını src-tauri/icons/icon.png'den üretir.

Kullanım: python3 scripts/msix-assets.py
Çıktı: src-tauri/msix/Assets/*.png (ölçek ve hedef boyut çeşitleri; makepri ile
resources.pri'ye derlenir).
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src-tauri" / "icons" / "icon.png"
OUT = ROOT / "src-tauri" / "msix" / "Assets"

# (ad, temel genişlik, temel yükseklik, logo/kutu oranı)
TILES = [
    ("StoreLogo", 50, 50, 1.0),
    ("Square44x44Logo", 44, 44, 1.0),
    ("Square71x71Logo", 71, 71, 0.8),
    ("Square150x150Logo", 150, 150, 0.66),
    ("Wide310x150Logo", 310, 150, 0.66),
    ("Square310x310Logo", 310, 310, 0.66),
]
SCALES = [100, 125, 150, 200, 400]
TARGET_SIZES = [16, 24, 32, 48, 256]


def place(src: Image.Image, w: int, h: int, ratio: float) -> Image.Image:
    side = max(1, round(min(w, h) * ratio))
    logo = src.resize((side, side), Image.LANCZOS)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    canvas.paste(logo, ((w - side) // 2, (h - side) // 2), logo)
    return canvas


def main() -> None:
    src = Image.open(SRC).convert("RGBA")
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.png"):
        old.unlink()
    for name, w, h, ratio in TILES:
        for s in SCALES:
            img = place(src, round(w * s / 100), round(h * s / 100), ratio)
            img.save(OUT / f"{name}.scale-{s}.png")
    for t in TARGET_SIZES:
        img = place(src, t, t, 1.0)
        img.save(OUT / f"Square44x44Logo.targetsize-{t}.png")
        img.save(OUT / f"Square44x44Logo.targetsize-{t}_altform-unplated.png")
        img.save(OUT / f"Square44x44Logo.targetsize-{t}_altform-lightunplated.png")
    print(f"{len(list(OUT.glob('*.png')))} dosya -> {OUT}")


if __name__ == "__main__":
    main()
