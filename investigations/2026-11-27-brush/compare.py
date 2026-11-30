from PIL import Image, ImageDraw
names = [("m0_before.png", "Before"), ("m1_kept_level.png", "Smooth: roads kept level (new, C on)"), ("m2_like_land.png", "Smooth: roads like land (old)")]
ims = [Image.open(n).crop((0, 40, 1350, 1050)).resize((675, 505)) for n, _ in names]
out = Image.new("RGB", (675 * 3 + 20, 545), (20, 22, 26))
d = ImageDraw.Draw(out)
for k, (im, (_, label)) in enumerate(zip(ims, names)):
    out.paste(im, (k * 685, 40))
    d.text((k * 685 + 8, 12), label, fill=(232, 176, 74))
out.save("smooth_compare.png")
