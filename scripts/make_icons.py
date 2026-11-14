#!/usr/bin/env python3
"""Генерация всех иконок botyaratalk-desktop из одного «чертежа».

Зачем скрипт, а не готовые PNG в репозитории: иконки нужны в семи размерах
для бандла, двух состояниях трея (микрофон включён/выключен) и шаблоне для
экрана настройки. Держать 20 бинарников руками — боль; правим один файл,
запускаем `python3 scripts/make_icons.py` — все PNG пересобираются.

Используется Pillow (чистый Python, ставится в dev-окружении или CI).
Цвета взяты из темы Catppuccin Mocha — той же, что по умолчанию в вебе:
  base #1e1e2e · mauve #cba6f7 · green #a6e3a1 · red #f38ba8
"""

from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "src-tauri" / "icons"
TRAY = ICONS / "tray"

BASE = (30, 30, 46, 255)          # #1e1e2e — фон «пузыря»
MAUVE = (203, 166, 247, 255)      # #cba6f7 — акцент
GREEN = (166, 227, 161, 255)      # #a6e3a1 — микрофон включён
RED = (243, 139, 168, 255)        # #f38ba8 — микрофон выключен
WHITE = (255, 255, 255, 255)

SS = 8  # суперсэмплинг: рисуем крупно, уменьшаем — получаем гладкие края


def _rounded_bubble(draw: ImageDraw.ImageDraw, s: int, fill) -> None:
    """Пузырь сообщения с «хвостиком» — пропорции как у favicon веб-версии.

    Хвост рисуем толстым треугольником, у которого верхняя грань уходит
    внутрь пузыря (иначе на стыке видна ступенька), а кончик скругляем
    кружком — так силуэт остаётся мягким на мелких размерах.
    """
    left, right = s * 0.165, s * 0.835
    top, bottom = s * 0.155, s * 0.685
    radius = s * 0.135
    draw.rounded_rectangle((left, top, right, bottom), radius=radius, fill=fill)

    # хвост: вертикальная левая кромка, широкая база, скруглённый кончик
    tip_x, tip_y = s * 0.262, s * 0.832
    draw.polygon(
        [
            (s * 0.245, s * 0.600),
            (s * 0.415, s * 0.640),
            (tip_x, tip_y),
        ],
        fill=fill,
    )
    tip_r = s * 0.026
    draw.ellipse((tip_x - tip_r, tip_y - tip_r, tip_x + tip_r, tip_y + tip_r), fill=fill)


def _equalizer(draw: ImageDraw.ImageDraw, s: int, color) -> None:
    """Три «столбика эквалайзера» внутри пузыря — голос в мессенджере.

    Раньше внутри пузыря были точки («просто болтовня»); теперь голосовой
    силуэт совпадает с новым favicon веб-версии.
    """
    cy = s * 0.420
    bw = s * 0.058
    # (центр по x, высота столбика) — средний выше всех
    bars = (
        (s * 0.395, s * 0.130),
        (s * 0.500, s * 0.260),
        (s * 0.605, s * 0.195),
    )
    for cx, height in bars:
        top = cy - height / 2
        draw.rounded_rectangle(
            (cx - bw / 2, top, cx + bw / 2, top + height),
            radius=bw / 2,
            fill=color,
        )


def app_icon(size: int) -> Image.Image:
    """Основная иконка приложения: скруглённый квадрат + пузырь + эквалайзер."""
    s = size * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # фон: скруглённый квадрат цвета mauve (как favicon у веба)
    d.rounded_rectangle((0, 0, s - 1, s - 1), radius=s * 0.235, fill=MAUVE)
    _rounded_bubble(d, s, BASE)
    _equalizer(d, s, MAUVE)
    return img.resize((size, size), Image.LANCZOS)


def tray_icon(mic_on: bool) -> Image.Image:
    """Иконка трея 64×64: пузырь + значок микрофона (зелёный/красный+перечёркнутый).

    Рисуем в белом+акценте на прозрачном фоне. Под Windows/macOS иконка уходит
    как «шаблонная» (монохром), под Linux GTK покажет как есть.
    """
    s = 64 * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    color = GREEN if mic_on else RED

    # корпус микрофона: капсула + «подкова»-стойка + ножка
    cx = s * 0.5
    bw, bh = s * 0.20, s * 0.34
    top = s * 0.14
    d.rounded_rectangle((cx - bw / 2, top, cx + bw / 2, top + bh), radius=bw / 2, fill=color)

    arc_box = (cx - s * 0.29, top + bh * 0.42, cx + s * 0.29, top + bh * 1.55)
    width = max(2, int(s * 0.055))
    d.arc(arc_box, start=10, end=170, fill=color, width=width)

    d.line((cx, top + bh * 1.46, cx, top + bh * 1.74), fill=color, width=width)
    d.line(
        (cx - s * 0.15, top + bh * 1.74, cx + s * 0.15, top + bh * 1.74),
        fill=color,
        width=width,
    )

    if not mic_on:
        # перечёркиваем: диагональ поверх микрофона
        d.line(
            (s * 0.13, s * 0.87, s * 0.87, s * 0.13),
            fill=RED,
            width=int(s * 0.085),
        )

    return img.resize((64, 64), Image.LANCZOS)


def setup_logo(size: int = 128) -> Image.Image:
    """Логотип для левой колонки экрана настройки (без фона-квадрата)."""
    s = size * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, s - 1, s - 1), radius=s * 0.235, fill=MAUVE)
    _rounded_bubble(d, s, BASE)
    _equalizer(d, s, MAUVE)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    TRAY.mkdir(parents=True, exist_ok=True)
    ICONS.mkdir(parents=True, exist_ok=True)

    sizes = {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
        "StoreLogo.png": 50,
        "Square30x30Logo.png": 30,
        "Square44x44Logo.png": 44,
        "Square71x71Logo.png": 71,
        "Square89x89Logo.png": 89,
        "Square107x107Logo.png": 107,
        "Square142x142Logo.png": 142,
        "Square150x150Logo.png": 150,
        "Square284x284Logo.png": 284,
        "Square310x310Logo.png": 310,
    }
    for name, size in sizes.items():
        path = ICONS / name
        app_icon(size).save(path)
        print(f"  {path.relative_to(ROOT)}  {size}×{size}")

    # .ico для Windows (сразу все размеры) и .icns-подобный набор для macOS
    app_icon(256).save(ICONS / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    print(f"  {(ICONS / 'icon.ico').relative_to(ROOT)}  multi-size")

    for on in (True, False):
        name = "mic-on.png" if on else "mic-off.png"
        path = TRAY / name
        tray_icon(on).save(path)
        print(f"  {path.relative_to(ROOT)}  64×64")

    path = ROOT / "ui" / "logo.png"
    path.parent.mkdir(parents=True, exist_ok=True)
    setup_logo(128).save(path)
    print(f"  {path.relative_to(ROOT)}  128×128")

    # macOS .icns собирается только на macOS (iconutil) — см. README.
    print("готово")


if __name__ == "__main__":
    main()
