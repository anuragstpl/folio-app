#!/usr/bin/env python3
"""Writes a small EPUB 3 with three short chapters of original text (for the emulator test)."""
import sys
import zipfile

out = sys.argv[1]
chapters = []
for n, title in enumerate(["The Lighthouse Keeper", "Fog on the Water", "Morning"], 1):
    paras = "".join(
        f"<p>Paragraph {i} of chapter {n}. The keeper climbed the iron stairs again, counting each step "
        f"out loud, because counting kept the wind out of his head and the lamp needed him tonight.</p>"
        for i in range(1, 25)
    )
    chapters.append((f"c{n}.xhtml", title, f'<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>{title}</title></head><body><h1>{title}</h1>{paras}</body></html>'))
opf = ('<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">'
       '<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">folio-smoke-1</dc:identifier>'
       '<dc:title>The Lamp at Gull Point</dc:title><dc:creator>Folio Test</dc:creator><dc:language>en</dc:language></metadata><manifest>'
       '<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>'
       + "".join(f'<item id="c{i}" href="{f}" media-type="application/xhtml+xml"/>' for i, (f, _, _) in enumerate(chapters, 1))
       + '</manifest><spine>' + "".join(f'<itemref idref="c{i}"/>' for i in range(1, len(chapters) + 1)) + '</spine></package>')
nav = ('<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol>'
       + "".join(f'<li><a href="{f}">{t}</a></li>' for f, t, _ in chapters) + '</ol></nav></body></html>')
with zipfile.ZipFile(out, "w") as z:
    z.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip", compress_type=zipfile.ZIP_STORED)
    z.writestr("META-INF/container.xml", '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>', compress_type=zipfile.ZIP_DEFLATED)
    z.writestr("OEBPS/content.opf", opf, compress_type=zipfile.ZIP_DEFLATED)
    z.writestr("OEBPS/nav.xhtml", nav, compress_type=zipfile.ZIP_DEFLATED)
    for f, _, body in chapters:
        z.writestr(f"OEBPS/{f}", body, compress_type=zipfile.ZIP_DEFLATED)
