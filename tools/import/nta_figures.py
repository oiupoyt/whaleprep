#!/usr/bin/env python3
"""Cut the figures listed in nta_figures.json out of NTA's question papers.

Usage: nta_figures.py PAPERS [--out static/qimg/nta]

PAPERS holds the PDFs under their names on nta.ac.in, such as Paper_20250910120131.pdf. Needs pdftohtml (poppler) and
Pillow. Every file name ends in a hash of the picture, so a cut that comes out differently stops the run.
"""
import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

HERE = Path(__file__).resolve().parent
LIST = HERE / "nta_figures.json"
OUT = HERE.parent.parent / "static/qimg/nta"
MARGIN = 8
WHITE = 232  # the papers' background is JPEG white, which is seldom exactly 255
WHITE_IF_SHADED = 252  # some figures have areas shaded in a grey as light as 230
INK = 225


class CutError(Exception): ...


def read_list():
    return json.loads(LIST.read_text())


def uses(question):
    """[(place, cut)] with places named stem1, stem2, ... and A to D."""
    return [(f"stem{n}", cut) for n, cut in enumerate(question["stem"], 1)] + sorted(question["options"].items())


def _is_coloured(image):
    red, green, blue = image.split()
    spread = ImageChops.lighter(ImageChops.difference(red, blue), ImageChops.difference(red, green))
    return sum(spread.histogram()[60:]) > 0.002 * image.width * image.height


def _ink(image):
    return image.convert("L").point(lambda v: 255 if v < INK else 0)


def _drop_specks(image):
    """Clear a mark of a few pixels that alone holds an edge of the picture 8 or more pixels out."""
    while True:
        ink = _ink(image)
        box = ink.getbbox()
        if box is None: raise CutError("nothing is drawn here")
        for strip in ((box[0], box[1], box[0] + 4, box[3]), (box[0], box[1], box[2], box[1] + 4),
                      (box[2] - 4, box[1], box[2], box[3]), (box[0], box[3] - 4, box[2], box[3])):
            found = ink.crop(strip).getbbox()
            speck = (strip[0] + found[0], strip[1] + found[1], strip[0] + found[2], strip[1] + found[3])
            if speck[2] - speck[0] > 4 or speck[3] - speck[1] > 4: continue
            rest = ink.copy()
            ImageDraw.Draw(rest).rectangle((speck[0], speck[1], speck[2] - 1, speck[3] - 1), fill=0)
            left = rest.getbbox()
            if left and max(left[0] - box[0], left[1] - box[1], box[2] - left[2], box[3] - left[3]) >= 8:
                ImageDraw.Draw(image).rectangle((speck[0], speck[1], speck[2] - 1, speck[3] - 1), fill="white")
                break
        else:
            return image


def cut_out(image, cut):
    """The picture inside the box, on clean white with an even margin. Without a box, the whole image. `clear` lists
    areas to blank out first, and `shaded` keeps light grey areas."""
    image = image.convert("RGB")
    for area in cut.get("clear", []): ImageDraw.Draw(image).rectangle(area, fill="white")
    if "box" in cut: image = image.crop(cut["box"])
    if not _is_coloured(image): image = image.convert("L")
    white = WHITE_IF_SHADED if cut.get("shaded") else WHITE
    image = image.point([255 if v >= white else round(v * 255 / white) for v in range(256)] * len(image.getbands()))
    image = _drop_specks(image)
    image = image.crop(_ink(image).getbbox())
    framed = Image.new(image.mode, (image.width + 2 * MARGIN, image.height + 2 * MARGIN), "white")
    framed.paste(image, (MARGIN, MARGIN))
    return framed


def file_name(question_id, place, picture):
    pixels = f"{picture.mode}{picture.size}".encode() + picture.tobytes()
    return f"{question_id[:24]}-{place}-{hashlib.sha1(pixels).hexdigest()[:8]}.webp"


def cut_all(papers, out, listed=None):
    listed = listed or read_list()
    out.mkdir(parents=True, exist_ok=True)
    by_pdf, written = defaultdict(list), 0
    for sid, question in listed["questions"].items(): by_pdf[question["pdf"]].append((sid, question))
    for pdf, questions in sorted(by_pdf.items()):
        with tempfile.TemporaryDirectory() as folder:
            subprocess.run(["pdftohtml", "-xml", "-hidden", "-q", papers / f"{pdf}.pdf", Path(folder) / "p"], check=True, stderr=subprocess.DEVNULL)
            for sid, question in questions:
                for place, cut in uses(question):
                    picture = cut_out(Image.open(Path(folder) / cut["image"]), cut)
                    name = file_name(sid, place, picture)
                    if name != cut["file"]: raise CutError(f"{sid} {place}: cut {name}, expected {cut['file']}")
                    picture.save(out / name, lossless=True, quality=100, method=6)
                    written += 1
    return written


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("papers", type=Path)
    ap.add_argument("--out", type=Path, default=OUT)
    args = ap.parse_args()
    try:
        print("wrote", cut_all(args.papers, args.out), "figures to", args.out)
    except CutError as e:
        sys.exit(f"stopped: {e}")


if __name__ == "__main__":
    main()
