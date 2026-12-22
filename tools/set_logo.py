"""Change AUREL's logo everywhere: inside the app, the window, the taskbar and the installer.

Usage:  python tools/set_logo.py my-logo.png        (PNG, JPG, WebP or SVG; square works best)
Then:   tools/build.ps1 -Run

Needs Pillow (pip install pillow). SVG files also need Google Chrome.
"""
import base64, io, pathlib, subprocess, sys, tempfile
from PIL import Image

ROOT = pathlib.Path(__file__).parents[1]
CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def render_svg(path):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        page, shot = pathlib.Path(tmp, "p.html"), pathlib.Path(tmp, "p.png")
        page.write_text(f'<body style="margin:0"><img src="{path.as_uri()}" width="512" height="512">', "utf-8")
        subprocess.run([CHROME, "--headless=new", "--allow-file-access-from-files", "--default-background-color=00000000",
                        f"--user-data-dir={tmp}/c", "--force-device-scale-factor=1", "--window-size=512,700",
                        f"--screenshot={shot}", page.as_uri()], check=True, timeout=50, capture_output=True)
        return Image.open(shot).convert("RGBA").crop((0, 0, 512, 512))


def main(source):
    if source.suffix.lower() == ".svg":
        svg, image = source.read_text("utf-8"), render_svg(source)
    else:
        image = Image.open(source).convert("RGBA")
        side = max(image.size)
        square = Image.new("RGBA", (side, side))
        square.paste(image, ((side - image.width) // 2, (side - image.height) // 2))
        image = square.resize((512, 512), Image.LANCZOS)
        data = io.BytesIO()
        image.save(data, "PNG")
        svg = ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><image width="512" height="512" '
               f'href="data:image/png;base64,{base64.b64encode(data.getvalue()).decode()}"/></svg>')
    icons = [image.resize((s, s), Image.LANCZOS) for s in SIZES]
    icons[-1].save(ROOT / "assets/branding/aurel.ico", sizes=[(s, s) for s in SIZES], append_images=icons[:-1])
    (ROOT / "assets/logo.svg").write_text(svg, "utf-8")
    print("Logo changed. Now run: tools\\build.ps1 -Run")


if __name__ == "__main__":
    if len(sys.argv) != 2 or not pathlib.Path(sys.argv[1]).is_file():
        sys.exit(__doc__)
    main(pathlib.Path(sys.argv[1]).resolve())
