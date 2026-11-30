from PIL import Image
a = Image.open("b0_placed_before.png"); b = Image.open("b2_placed_after.png")
boxes = {"PO_worn": (480, 470, 860, 720), "PA_asphalt": (1100, 380, 1480, 630)}
out = Image.new("RGB", (760, 500), "black")
for row, (k, bx) in enumerate(boxes.items()):
    out.paste(a.crop(bx), (0, row * 250)); out.paste(b.crop(bx), (380, row * 250))
out.save("crop_placed_before_after.png")
