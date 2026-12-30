"""Draws assets/kaito.ico + kaito.png + kaito.icns: the notch's bump eyes (two 5x10 white pills, 5 apart) on a black head."""
from PIL import Image, ImageDraw

S = 1024  # draw big, downsample for clean edges
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((32, 32, S - 32, S - 32), radius=230, fill=(0, 0, 0, 255))
u = 34  # one eye unit (the notch uses 5 x 10 px eyes with a 5 px gap)
w, h, gap = 5 * u, 10 * u, 5 * u
x0, y0 = (S - (2 * w + gap)) // 2, (S - h) // 2
for i in range(2):
    x = x0 + i * (w + gap)
    d.rounded_rectangle((x, y0, x + w, y0 + h), radius=w // 2, fill=(255, 255, 255, 255))

big = img.resize((256, 256), Image.LANCZOS)
big.save("assets/kaito.png")
big.save("assets/kaito.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
# Mac icons keep a clear margin: an 824 px shape on a 1024 px canvas
mac = Image.new("RGBA", (S, S), (0, 0, 0, 0))
head = img.crop((32, 32, S - 32, S - 32)).resize((824, 824), Image.LANCZOS)
mac.paste(head, (100, 100))
mac.save("assets/kaito.icns")
