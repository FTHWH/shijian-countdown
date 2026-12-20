# -*- coding: utf-8 -*-
"""时笺 · 应用图标生成脚本（Pillow + numpy）。

生成：
    assets/icon.png   256×256 RGBA，圆角蓝渐变底 + 白色沙漏与金色流沙 + 星点
    assets/icon.ico   16 / 24 / 32 / 48 / 64 / 128 / 256 多尺寸（PNG 压缩帧）

设计稿为 1024×1024，先以 2× 超采样绘制 2048×2048 母版，再按各目标尺寸用
LANCZOS 缩放（ICO 的每一帧都由母版单独缩放后通过 append_images 写入）。
直接运行（项目根目录）：
    python tools/make_icon.py
"""
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

try:
    ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
except NameError:  # 通过 stdin 管道执行时没有 __file__
    ROOT = os.getcwd()
ASSETS = os.path.join(ROOT, "assets")

# ---------------------------------------------------------------- 基础参数
D = 1024.0          # 设计稿边长
M = 2048            # 母版边长（2× 超采样）
SS = 2.0            # 母版 / 设计稿
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]

# 色板
BLUE_TOP = np.array([22, 119, 217], dtype=np.float32) / 255.0      # #1677D9
BLUE_BOTTOM = np.array([61, 155, 236], dtype=np.float32) / 255.0   # #3D9BEC
BLUE_DEEP = np.array([8, 66, 150], dtype=np.float32) / 255.0
WHITE = np.array([1.0, 1.0, 1.0], dtype=np.float32)
SAND_TOP = np.array([255, 231, 176], dtype=np.float32) / 255.0
SAND_MID = np.array([255, 208, 116], dtype=np.float32) / 255.0
SAND_BOT = np.array([245, 165, 44], dtype=np.float32) / 255.0


def smoothstep(e0, e1, v):
    t = np.clip((v - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def mix(a, b, t):
    return a * (1.0 - t) + b * t


def design_grid():
    """母版像素中心的 1024 设计坐标。"""
    yy, xx = np.mgrid[0:M, 0:M].astype(np.float32)
    return (xx + 0.5) / SS, (yy + 0.5) / SS


def rounded_box_sd(x, y, half, radius, cx=512.0, cy=512.0):
    """圆角正方形（或圆角矩形）的有符号距离；内部为负。"""
    qx = np.abs(x - cx) - (half - radius)
    qy = np.abs(y - cy) - (half - radius)
    return (np.sqrt(np.maximum(qx, 0.0) ** 2 + np.maximum(qy, 0.0) ** 2)
            + np.minimum(np.maximum(qx, qy), 0.0) - radius)


# ---------------------------------------------------------------- 沙漏轮廓
C = 512.0
HALF_W = 132.0
WAIST = 24.0
GLASS_SPAN = 244.0        # 中心到玻璃上 / 下沿
GLASS_TOP, GLASS_BOT = C - GLASS_SPAN, C + GLASS_SPAN
BAR_HALF = 194.0
BAR_H = 54.0
BAR_TOP = (C - 298.0, C - 298.0 + BAR_H)       # 214 .. 268
BAR_BOT = (C + 244.0, C + 244.0 + BAR_H)       # 756 .. 810
BAR_R = 27.0
SAND_INSET = 28.0


def glass_half(y):
    """玻璃在纵坐标 y 处的半宽：平滑的双曲线形沙漏，腰部圆润。"""
    return WAIST + HALF_W * ((y - C) / GLASS_SPAN) ** 2


def build_silhouette():
    """返回 (white_mask, shadow_mask)：白色沙漏（玻璃 + 上下横杠）的设计坐标掩码。"""
    x, y = design_grid()
    dx = x - C
    # 玻璃：|dx| <= glass_half(y)，GLASS_TOP..GLASS_BOT
    glass = (np.abs(dx) <= glass_half(y)) & (y >= GLASS_TOP) & (y <= GLASS_BOT)
    # 上下横杠：圆角矩形
    bars = np.zeros_like(glass)
    for y0 in (BAR_TOP[0], BAR_BOT[0]):
        yc = y0 + BAR_H * 0.5
        qx = np.abs(dx) - (BAR_HALF - BAR_R)
        qy = np.abs(y - yc) - (BAR_H * 0.5 - BAR_R)
        sd = np.sqrt(np.maximum(qx, 0.0) ** 2 + np.maximum(qy, 0.0) ** 2) + np.minimum(np.maximum(qx, qy), 0.0) - BAR_R
        bars |= sd <= 0.0
    sil = (glass | bars).astype(np.float32)
    return sil


def build_sand():
    """返回 (sand_mask, highlight_mask)：流沙与顶部高光，均在 1024 设计坐标。"""
    x, y = design_grid()
    dx = x - C
    adx = np.abs(dx)
    inner = np.maximum(glass_half(y) - SAND_INSET, 0.0)

    # 1) 上半球：正在漏下的沙面（中间略凹），从 y≈384 收到颈部。
    surf = np.where(adx < 34.0, 384.0 + 10.0 * (1.0 - (dx / 34.0) ** 2), 384.0)
    top = (y >= surf) & (y <= C) & (adx <= inner)

    # 2) 细沙流：从颈部上方一路落到下方沙堆。
    stream_half = 5.6 - 2.0 * np.clip((y - 452.0) / 190.0, 0.0, 1.0)
    stream = (np.abs(dx) <= stream_half) & (y >= 452.0) & (y <= 642.0)

    # 3) 下半球：圆润的沙堆。
    pile_top = 628.0 + 44.0 * (np.minimum(adx, 108.0) / 100.0) ** 2
    pile = (y >= pile_top) & (y <= GLASS_BOT) & (adx <= inner)

    sand = (top | stream | pile).astype(np.float32)
    # 沙堆顶面的柔光高光带。
    highlight = ((y >= pile_top) & (y <= pile_top + 7.0) & (adx <= inner) & (y <= GLASS_BOT)).astype(np.float32)
    return sand, highlight


# ---------------------------------------------------------------- 星点
def sparkle_poly(cx, cy, r, k=0.15, steps=14):
    tips = [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)]
    ctrls = [(cx + k * r, cy - k * r), (cx + k * r, cy + k * r),
             (cx - k * r, cy + k * r), (cx - k * r, cy - k * r)]
    pts = []
    for i in range(4):
        p0, p1, p2 = tips[i], ctrls[i], tips[(i + 1) % 4]
        for j in range(steps):
            t = j / steps
            u = 1.0 - t
            pts.append(((u * u * p0[0] + 2 * u * t * p1[0] + t * t * p2[0]) * SS,
                        (u * u * p0[1] + 2 * u * t * p1[1] + t * t * p2[1]) * SS))
    return pts


def build_sparkle_mask():
    """白色星点掩码（2048 母版）：右上为主，左下呼应，另有几颗星尘。"""
    im = Image.new("L", (M, M), 0)
    d = ImageDraw.Draw(im)
    # (cx, cy, r, k, alpha)
    stars = [
        (818.0, 190.0, 49.0, 0.15, 255),   # 右上主星
        (879.0, 284.0, 21.0, 0.15, 235),   # 右上小星
        (196.0, 802.0, 30.0, 0.15, 235),   # 左下小星
        (872.0, 778.0, 14.0, 0.15, 205),   # 右下微星
    ]
    for cx, cy, r, k, a in stars:
        d.polygon(sparkle_poly(cx, cy, r, k), fill=a)
    dots = [(818.0, 318.0, 9.5, 190), (148.0, 744.0, 9.0, 170),
            (842.0, 838.0, 8.0, 130), (242.0, 712.0, 6.0, 150)]
    for cx, cy, r, a in dots:
        d.ellipse([(cx - r) * SS, (cy - r) * SS, (cx + r) * SS, (cy + r) * SS], fill=a)
    return np.asarray(im, dtype=np.float32) / 255.0


def build_rim_mask():
    """内缘高光：贴着圆角方形边缘的一圈极淡白线，做出玻璃质感。"""
    im = Image.new("L", (M, M), 0)
    d = ImageDraw.Draw(im)
    inset = 13.0
    rr = 219.0
    d.rounded_rectangle([inset * SS, inset * SS, (D - inset) * SS, (D - inset) * SS],
                        radius=rr * SS, outline=255, width=int(round(6.0 * SS)))
    return np.asarray(im, dtype=np.float32) / 255.0


# ---------------------------------------------------------------- 母版合成
def build_master():
    x, y = design_grid()

    # 1) 蓝渐变底：左上 #1677D9 → 右下 #3D9BEC，略带弧度的过渡更通透。
    t = np.clip((x * 0.56 + y * 0.44) / D, 0.0, 1.0)
    t = t * t * (3.0 - 2.0 * t) * 0.55 + t * 0.45
    col = BLUE_TOP[None, None, :] * (1.0 - t[..., None]) + BLUE_BOTTOM[None, None, :] * t[..., None]

    # 2) 左上柔光、右下深蓝压角、中心提亮（让白色沙漏浮起来）。
    g_hi = np.exp(-(((x - 250.0) ** 2 + (y - 160.0) ** 2) / (2.0 * 265.0 ** 2))).astype(np.float32)
    col = mix(col, WHITE[None, None, :], (0.20 * g_hi)[..., None])

    g_lo = np.exp(-(((x - 880.0) ** 2 + (y - 930.0) ** 2) / (2.0 * 265.0 ** 2))).astype(np.float32)
    col = mix(col, BLUE_DEEP[None, None, :], (0.24 * g_lo)[..., None])

    g_ctr = np.exp(-(((x - 512.0) ** 2 + (y - 520.0) ** 2) / (2.0 * 260.0 ** 2))).astype(np.float32)
    col = mix(col, WHITE[None, None, :], (0.10 * g_ctr)[..., None])

    # 一条很淡的斜向玻璃反光带。
    band = np.exp(-(((x * 0.72 - y * 0.28) - 150.0) / 120.0) ** 2).astype(np.float32)
    col = mix(col, WHITE[None, None, :], (0.055 * band)[..., None])

    # 嵌在 tile 内部的一层底边压暗，增加一点纵深。
    bottom_shade = smoothstep(780.0, 1030.0, y) * 0.10
    col = mix(col, BLUE_DEEP[None, None, :], bottom_shade[..., None])

    # 3) 白色沙漏投影：用高斯模糊的轮廓做个柔和落影，再叠白色主体。
    sil = build_silhouette()
    sil_im = Image.fromarray((sil * 255).astype(np.uint8))
    blur = np.asarray(sil_im.filter(ImageFilter.GaussianBlur(radius=40.0)), dtype=np.float32) / 255.0
    shifted = np.zeros_like(blur)
    dy = 30
    shifted[dy:, :] = blur[:-dy, :]
    col = mix(col, BLUE_DEEP[None, None, :], (0.46 * shifted)[..., None])

    col = mix(col, WHITE[None, None, :], sil[..., None])

    # 4) 金色流沙（竖向渐变：上浅下深）+ 沙堆顶面高光。
    sand, highlight = build_sand()
    sy = np.clip((y - 384.0) / (756.0 - 384.0), 0.0, 1.0)
    sand_col = np.where(
        sy[..., None] < 0.55,
        SAND_TOP[None, None, :] * (1.0 - (sy / 0.55)[..., None]) + SAND_MID[None, None, :] * (sy / 0.55)[..., None],
        SAND_MID[None, None, :] * (1.0 - ((sy - 0.55) / 0.45)[..., None]) + SAND_BOT[None, None, :] * ((sy - 0.55) / 0.45)[..., None],
    )
    col = mix(col, sand_col, sand[..., None])
    # 顶面柔光：让沙堆有烘焙质感。
    col = mix(col, np.array([1.0, 0.965, 0.84], dtype=np.float32)[None, None, :], (0.55 * highlight)[..., None])

    # 5) 星点与星尘。
    stars = build_sparkle_mask()
    col = mix(col, WHITE[None, None, :], (0.96 * stars)[..., None])

    # 6) 内缘高光。
    rim = build_rim_mask()
    col = mix(col, WHITE[None, None, :], (0.20 * rim)[..., None])

    # 7) 圆角方形 alpha 蒙版。
    sd = rounded_box_sd(x, y, 512.0, 232.0)
    alpha = np.clip(0.5 - sd * 1.25, 0.0, 1.0)

    rgba = np.concatenate([np.clip(col, 0.0, 1.0), alpha[..., None]], axis=-1)
    img = Image.fromarray((rgba * 255.0 + 0.5).astype(np.uint8), mode="RGBA")
    return img


def downsample(master, size):
    """母版 → 目标尺寸。小尺寸用多步 LANCZOS，并保留透明边缘的干净像素。"""
    im = master.resize((size, size), Image.Resampling.LANCZOS)
    return im


def main():
    os.makedirs(ASSETS, exist_ok=True)
    master = build_master()

    png_path = os.path.join(ASSETS, "icon.png")
    ico_path = os.path.join(ASSETS, "icon.ico")

    frames = {}
    for s in ICO_SIZES:
        frames[s] = downsample(master, s)

    # PNG：256×256 RGBA
    frames[256].save(png_path, "PNG", optimize=True)

    # ICO：每帧独立从母版缩放（避免 Pillow 用单图二次缩放导致小尺寸发糊）
    ico_main = frames[256]
    append = [frames[s] for s in ICO_SIZES if s != 256]
    ico_main.save(ico_path, format="ICO", sizes=[(s, s) for s in ICO_SIZES], append_images=append)

    # 校验：读取 ICO 每帧尺寸，确认 PNG 为 256×256 RGBA。
    with Image.open(png_path) as im:
        assert im.size == (256, 256) and im.mode == "RGBA", (im.size, im.mode)
        png_bytes = os.path.getsize(png_path)
    with Image.open(ico_path) as im:
        got = sorted(im.ico.sizes())
    want = sorted((s, s) for s in ICO_SIZES)
    assert got == want, (got, want)
    ico_bytes = os.path.getsize(ico_path)
    print(f"icon.png : 256x256 RGBA, {png_bytes} bytes -> {png_path}")
    print(f"icon.ico : {len(got)} frames {[g[0] for g in got]}, {ico_bytes} bytes -> {ico_path}")


if __name__ == "__main__":
    main()
