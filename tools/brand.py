"""Generate every AUREL brand asset from one geometry. Needs Pillow and Chrome.
Usage: python tools/brand.py"""
import pathlib, subprocess, tempfile
from PIL import Image

OUT = pathlib.Path(__file__).parents[1] / "assets/branding"
CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"

# 64-unit grid. The A is a portal; the horizon cuts it, and below it the form is a dimmed reflection.
# At full scale the 4-unit gap is exactly 1 px at 16x16.
ABOVE = "M26.6 8H37.4L50.4 40H42V34a10 10 0 0 0-20 0V40H13.6Z"
BELOW = "M12 44H22V56H7.1ZM42 44H52L56.9 56H42Z"
WORD = ("M0 40 15 0 30 40M46 0V25a14 14 0 0 0 28 0V0M92 40V0H106a11 11 0 0 1 0 22H92M106 22 118 40"
        "M156 0H134V40H156M134 20H152M172 0V40H192")

def mark(color, dim=.5):
    return f'<path fill="{color}" d="{ABOVE}"/><path fill="{color}" fill-opacity="{dim}" d="{BELOW}"/>'

def svg(box, body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}" role="img" aria-label="AUREL">{body}</svg>'

def word(color, x=0, y=0):
    return (f'<path transform="translate({x} {y})" fill="none" stroke="{color}" stroke-width="4.5" '
            f'stroke-linejoin="round" stroke-linecap="round" d="{WORD}"/>')

TILE = ('<defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="#2A2F36"/><stop offset="1" stop-color="#14171B"/>'
        '</linearGradient></defs><rect width="64" height="64" rx="14" fill="url(#g)"/>')

def icon(scale):
    inset = 32 * (1 - scale)
    return svg("0 0 64 64", TILE + f'<g transform="translate({inset} {inset}) scale({scale})">{mark("#E6EDF4", .55)}</g>')

files = {}
for name, color in (("dark", "#F0F1F2"), ("light", "#1B1D20"), ("mono-white", "#FFFFFF"), ("mono-black", "#000000")):
    files[f"symbol-{name}"] = svg("0 0 64 64", mark(color))
    files[f"wordmark-{name}"] = svg("-4 -4 200 48", word(color))
    files[f"logo-{name}"] = svg("0 0 284 64", mark(color) + word(color, 80, 12))
files["app-icon"] = icon(.72)
files["favicon"] = icon(1)   # full grid, so the horizon lands on whole pixels at 16 and 32

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in files.items():
        (OUT / f"{name}.svg").write_text(text + "\n", "utf-8")

    # One Chrome launch renders every size side by side; Pillow crops them.
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    x, cells, html = 0, [], ""
    for s in sizes:
        html += f'<img src="{(OUT / ("favicon.svg" if s <= 32 else "app-icon.svg")).as_uri()}" style="left:{x}px;width:{s}px;height:{s}px">'
        cells.append((x, s))
        x += s + 8
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "s.html").write_text(f"<style>body{{margin:0}}img{{position:absolute;top:0}}</style>{html}", "utf-8")
        subprocess.run([CHROME, "--headless=new", "--allow-file-access-from-files", "--default-background-color=00000000",
                        "--force-device-scale-factor=1", f"--user-data-dir={tmp / 'p'}", f"--window-size={x},600",
                        f"--screenshot={tmp / 's.png'}", (tmp / "s.html").as_uri()], check=True, timeout=50, capture_output=True)
        sheet = Image.open(tmp / "s.png").convert("RGBA")
    images = [sheet.crop((cx, 0, cx + s, s)) for cx, s in cells]
    assert all(i.getchannel("A").getextrema()[1] == 255 for i in images), "an icon size rendered empty"
    images[-1].save(OUT / "aurel-256.png")
    images[-1].save(OUT / "aurel.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
    images[0].save(OUT / "favicon.ico", sizes=[(16, 16), (32, 32)], append_images=[images[3]])
    assert Image.open(OUT / "aurel.ico").info["sizes"] == {(s, s) for s in sizes}

main()
