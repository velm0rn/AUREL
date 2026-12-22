"""Fail if any theme text drops below WCAG AA (4.5:1), including translucent
surfaces over the worst possible backdrop (pure white or pure black)."""
import pathlib, re

css = (pathlib.Path(__file__).parents[1] / "assets/themes/tokens.css").read_text("utf-8")

def parse(value):
    if value.startswith("#"):
        return [int(value[i:i + 2], 16) for i in (1, 3, 5)] + [1.0]
    return [float(n) for n in re.findall(r"[\d.]+", value)]

def over(top, under):
    return [top[i] * top[3] + under[i] * (1 - top[3]) for i in range(3)] + [1.0]

def luminance(c):
    r, g, b = (x / 12.92 if x <= .04045 else ((x + .055) / 1.055) ** 2.4 for x in (v / 255 for v in c[:3]))
    return .2126 * r + .7152 * g + .0722 * b

def contrast(a, b):
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + .05) / (lo + .05)

failures = 0
for theme in ("light", "dark"):
    block = re.search(r'\[data-theme="%s"\] \{(.*?)\n\}' % theme, css, re.S).group(1)
    t = {k: parse(v) for k, v in re.findall(r"--([\w-]+): (#\w{6}|rgba\([^)]+\));", block)}
    extremes = [[0, 0, 0, 1.0], [255, 255, 255, 1.0]]
    surfaces = {n: [over(t[n], e) for e in extremes] for n in ("shell", "popup")} | {"page": [t["page"]]}
    for base in ("shell", "popup", "page"):
        for n in ("control", "control-hover"):
            surfaces[f"{n} on {base}"] = [over(t[n], b) for b in surfaces[base]]
    checks = [(n, surfaces) for n in ("text", "text-secondary", "accent-text", "warning")]
    t["white"] = [255, 255, 255, 1.0]
    checks.append(("white", {"accent-fill": [t["accent-fill"]]}))
    for text, here in checks:
        name, worst = min(((n, min(contrast(t[text], b) for b in bs)) for n, bs in here.items()), key=lambda x: x[1])
        ok = worst >= 4.5
        failures += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {theme:5} {text:15} worst {worst:5.2f}:1 on {name}")
raise SystemExit(bool(failures))
