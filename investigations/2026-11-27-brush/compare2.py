from PIL import Image, ImageDraw
rows = [("v0_old_before.png", "Before (road climbing up the volcano)"), ("v1_old_level_road.png", "Level road x2 - OLD: flat shelf before the start"),
        ("v2_old_curve_path.png", "Curve path - OLD: flat pad, then a ridge"), ("v2_new_curve_path.png", "Curve path - NEW: the road keeps its climb")]
ims = [Image.open(n).crop((0, 40, 1350, 1050)).resize((600, 449)) for n, _ in rows]
out = Image.new("RGB", (1210, 2 * 489 + 10), (20, 22, 26))
d = ImageDraw.Draw(out)
for k, (im, (_, label)) in enumerate(zip(ims, rows)):
    x, y = (k % 2) * 610, (k // 2) * 494
    out.paste(im, (x, y + 34))
    d.text((x + 6, y + 10), label, fill=(232, 176, 74))
out.save("ends_compare.png")
