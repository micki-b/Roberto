"""Makes test PDFs in fixtures/out. Everyone and everything in them is made up.

Run: uv run --no-project --with reportlab --with pypdf --with pillow --with fpdf2 --with cryptography python scripts/make_fixtures.py
"""
import io, random, zlib
from pathlib import Path
from reportlab.pdfgen import canvas
from reportlab.lib.pagesizes import letter
from reportlab.graphics.barcode import code128, qr
from reportlab.graphics.shapes import Drawing
from reportlab.graphics import renderPDF
from PIL import Image, ImageDraw, ImageFont, ImageFilter
from pypdf import PdfReader, PdfWriter
from pypdf.generic import (ArrayObject, DecodedStreamObject, DictionaryObject, FloatObject,
                           NameObject, NumberObject, TextStringObject, BooleanObject)

OUT = Path(__file__).resolve().parent.parent / "fixtures" / "out"
OUT.mkdir(parents=True, exist_ok=True)
NAME, SPOUSE, CHILD = "Jordan Q Sample", "Alex R Sample", "Casey Sample"
# Numbers the Social Security Administration never issued, or voided after they were printed in ads.
SSN, SSN2, SSN3 = "219-09-9999", "078-05-1120", "042-10-3580"


def label(c, x, y, s, size=6):
    c.setFont("Helvetica", size); c.drawString(x, y, s)

def data(c, x, y, s, size=10):
    c.setFont("Courier", size); c.drawString(x, y, s)

def comb(c, x, y, s, pitch=14):
    for i, ch in enumerate(s.replace("-", "")):
        data(c, x + i * pitch, y, ch)
        c.line(x + i * pitch - 4, y - 3, x + i * pitch - 4, y + 10)

def form_1040(c):
    c.setFont("Helvetica-Bold", 14); c.drawString(40, 750, "Form 1040  U.S. Individual Income Tax Return (TEST FORM)")
    label(c, 40, 730, "Your first name and middle initial"); data(c, 40, 717, "JORDAN Q")
    label(c, 220, 730, "Last name"); data(c, 220, 717, "SAMPLE")
    label(c, 420, 730, "Your social security number"); comb(c, 424, 717, SSN)
    label(c, 40, 704, "If joint return, spouse's first name and middle initial"); data(c, 40, 691, "ALEX R")
    label(c, 220, 704, "Last name"); data(c, 220, 691, "SAMPLE")
    label(c, 420, 704, "Spouse's social security number"); data(c, 424, 691, "078 05 1120")
    label(c, 40, 678, "Home address (number and street). If you have a P.O. box, see instructions."); data(c, 40, 665, "1234 N Elm Street")
    label(c, 340, 678, "Apt. no."); data(c, 340, 665, "5B")
    label(c, 40, 652, "City, town, or post office. If you have a foreign address, also complete spaces below."); data(c, 40, 639, "Springfield")
    label(c, 340, 652, "State"); data(c, 340, 639, "IL")
    label(c, 400, 652, "ZIP code"); data(c, 400, 639, "62704")
    label(c, 40, 620, "Dependents (see instructions):", 8)
    label(c, 40, 610, "(1) First name"); label(c, 140, 610, "Last name"); label(c, 260, 610, "(2) Social security number"); label(c, 400, 610, "(3) Relationship to you")
    data(c, 40, 598, "CASEY"); data(c, 140, 598, "SAMPLE"); data(c, 260, 598, SSN3); data(c, 400, 598, "Daughter")
    rows = [("1a Total amount from Form(s) W-2, box 1", "94,281."), ("2b Taxable interest", "1,207."),
            ("9 Total income", "112,904."), ("11 Adjusted gross income", "108,450."),
            ("15 Taxable income", "81,250."), ("16 Tax", "9,340."), ("25a Federal income tax withheld", "12,118."),
            ("34 Overpaid", "2,778.")]
    for i, (l, v) in enumerate(rows):
        y = 570 - i * 16
        label(c, 40, y, l, 8); c.setFont("Courier", 10); c.drawRightString(560, y, v); c.line(40, y - 3, 570, y - 3)
    label(c, 40, 420, "35b Routing number", 8); comb(c, 200, 420, "021000021")
    label(c, 40, 400, "35d Account number", 8); comb(c, 200, 400, "00048213377"[:11])
    label(c, 40, 370, "Your occupation"); data(c, 40, 358, "Harbor Pilot")
    label(c, 200, 370, "If the IRS sent you an Identity Protection PIN, enter it here"); comb(c, 204, 356, "482913")
    label(c, 40, 340, "Phone no."); data(c, 80, 340, "(217) 555-0143")
    label(c, 220, 340, "Email address"); data(c, 270, 340, "jordan.sample@example.com")
    label(c, 40, 320, "Preparer's name"); data(c, 40, 308, "Robin Ledger")
    label(c, 300, 320, "PTIN"); data(c, 300, 308, "P01234567")
    label(c, 40, 296, "Firm's name"); data(c, 100, 296, "Quill & Ledger Tax LLC")
    label(c, 300, 296, "Firm's EIN"); data(c, 350, 296, "98-7654321")

def schedule(c, title):
    c.setFont("Helvetica-Bold", 12); c.drawString(40, 750, title)
    label(c, 40, 730, "Name(s) shown on return"); data(c, 40, 717, "Jordan Q & Alex R Sample")
    label(c, 420, 730, "Your social security number"); data(c, 424, 717, SSN)
    label(c, 40, 690, "Name of payer"); data(c, 40, 678, "First Harbor Bank"); data(c, 460, 678, "1,207.")
    c.setFont("Times-Roman", 11)
    c.drawString(40, 640, "Dear Mr. Sample, this confirms that Jordan sold 120 shares on 05/01/2024 for $4,310.22.")
    c.drawString(40, 624, "The sample size was 12. A copy was mailed to SAMPLE, JORDAN Q at 1234 North Elm St.")

def short_name():
    """A four-letter name in a box on one page, and in a sentence on the next."""
    c = canvas.Canvas(str(OUT / "short_name.pdf"), pagesize=letter, pageCompression=1)
    label(c, 40, 730, "Your first name and middle initial"); data(c, 40, 717, "NORA")
    c.showPage()
    c.setFont("Times-Roman", 11); c.drawString(40, 700, "A copy was mailed to Nora on 05/01/2024.")
    c.showPage()
    c.save()

def flat():
    c = canvas.Canvas(str(OUT / "flat.pdf"), pagesize=letter, pageCompression=1)
    c.setTitle("2024 Return of Jordan Sample"); c.setAuthor("Jordan Sample")
    form_1040(c); c.showPage()
    schedule(c, "SCHEDULE B  Interest and Ordinary Dividends"); c.showPage()
    c.setFont("Helvetica-Bold", 12); c.drawString(40, 750, "Form W-2 Wage and Tax Statement")
    label(c, 40, 730, "a Employee's social security number"); data(c, 40, 718, SSN)
    label(c, 40, 700, "b Employer identification number (EIN)"); data(c, 40, 688, "12-3456789")
    label(c, 40, 672, "c Employer's name, address, and ZIP code"); data(c, 40, 660, "Gull Point Pilots Inc"); data(c, 40, 648, "77 Wharf Road"); data(c, 40, 636, "Springfield, IL 62701")
    label(c, 40, 612, "e Employee's first name and initial"); data(c, 40, 600, "Jordan Q"); label(c, 200, 612, "Last name"); data(c, 200, 600, "Sample")
    label(c, 40, 584, "f Employee's address and ZIP code"); data(c, 40, 572, "1234 N Elm Street Apt 5B"); data(c, 40, 560, "Springfield, IL 62704")
    label(c, 360, 730, "1 Wages, tips, other compensation"); data(c, 360, 718, "94281.00")
    code = code128.Code128(f"{SSN}SAMPLE", barHeight=30, barWidth=1.1); code.drawOn(c, 60, 480)
    q = qr.QrCodeWidget("JORDAN SAMPLE " + SSN); d = Drawing(110, 110); d.add(q); renderPDF.draw(d, c, 400, 460)
    c.showPage(); c.save()

def grid():
    """Laid out like the 2025 Form 1040: labels start left of the keyword,
    dependents in columns, SSN boxes touching each other. Nothing else in the
    document repeats these names, so every box must be found by itself."""
    c = canvas.Canvas(str(OUT / "grid.pdf"), pagesize=letter)
    label(c, 36, 700, "Your first name and middle initial", 7.5); label(c, 253, 700, "Last name", 7.5); label(c, 469, 700, "Your social security number", 7.5)
    data(c, 38, 686, "JORDAN Q"); data(c, 255, 686, "SAMPLE"); data(c, 471, 686, "219099999")
    label(c, 36, 676, "If joint return, spouse\u2019s first name and middle initial", 7.5); label(c, 253, 676, "Last name", 7.5); label(c, 469, 676, "Spouse\u2019s social security number", 7.5)
    data(c, 38, 662, "ALEX R"); data(c, 255, 662, "OTHERNAME"); data(c, 471, 662, "078051120")
    label(c, 36, 480, "(see instructions)", 7); label(c, 100, 480, "(1) First name", 7); label(c, 100, 468, "(2) Last name", 7); label(c, 100, 456, "(3) SSN", 7); label(c, 100, 444, "(4) Relationship", 7)
    for i, (f, l, s, r) in enumerate([("CASEY", "SAMPLE", "042103580", "Daughter"), ("Robin Q", "Testperson", "062360749", "Son")]):
        x = 147 + i * 108; data(c, x, 480, f); data(c, x, 468, l); data(c, x, 444, r)
        for k, ch in enumerate(s): data(c, x + k * 12, 456, ch)
    c.showPage(); c.save()

def empty():
    """Empty boxes with the form's printed headings right below them."""
    c = canvas.Canvas(str(OUT / "empty.pdf"), pagesize=letter)
    def head(x, y, s): c.setFont("Times-Bold", 9); c.drawString(x, y, s)
    label(c, 36, 700, "Name(s) shown on return", 7.5); head(36, 688, "Part I Other Income For Individuals")
    label(c, 36, 660, "Your name", 7.5); head(36, 648, "How To Prepare Your Payment")
    label(c, 36, 620, "PAYER'S name, street address, city or town", 7.5); head(36, 608, "8a Other")
    label(c, 36, 580, "Name of payer", 7.5); head(36, 568, "Other")
    label(c, 36, 540, "Home address (number and street)", 7.5); head(36, 528, "1b Qualified dividends")
    c.setFont("Times-Roman", 10); c.drawString(36, 480, "Use this form for other income. Other amounts are For the Part I total.")
    c.showPage(); c.save()

# ---------------------------------------------------------------- forms
def acroform():
    buf = io.BytesIO(); c = canvas.Canvas(buf, pagesize=letter)
    label(c, 40, 730, "Your first name and middle initial"); label(c, 220, 730, "Last name"); label(c, 420, 730, "Your social security number")
    f = c.acroForm
    f.textfield(name="first", value="JORDAN Q", x=40, y=708, width=150, height=18, borderWidth=0)
    f.textfield(name="last", value="SAMPLE", x=220, y=708, width=150, height=18, borderWidth=0)
    f.textfield(name="ssn", value=SSN, x=420, y=708, width=150, height=18, borderWidth=0)
    f.checkbox(name="joint", checked=True, x=40, y=680, size=14)
    c.showPage(); c.save()
    w = PdfWriter(clone_from=PdfReader(buf))
    # A field without an appearance, as some software writes them.
    page = w.pages[0]; fields = w._root_object["/AcroForm"]["/Fields"]
    for name, v, rect, ff, ml in [("addr", "1234 N Elm Street", [40, 640, 240, 656], 0, None), ("comb", "219099999", [300, 640, 480, 656], 1 << 24, 9)]:
        d = DictionaryObject({NameObject("/Type"): NameObject("/Annot"), NameObject("/Subtype"): NameObject("/Widget"),
            NameObject("/FT"): NameObject("/Tx"), NameObject("/T"): TextStringObject(name), NameObject("/V"): TextStringObject(v),
            NameObject("/Ff"): NumberObject(ff), NameObject("/F"): NumberObject(4), NameObject("/DA"): TextStringObject("/Helv 10 Tf 0 g"),
            NameObject("/Rect"): ArrayObject([FloatObject(x) for x in rect])})
        if ml: d[NameObject("/MaxLen")] = NumberObject(ml)
        r = w._add_object(d); fields.append(r); page["/Annots"].append(r)
    w.write(str(OUT / "acroform.pdf"))

# ---------------------------------------------------------------- hostile
def stream(w, data, **kw):
    s = DecodedStreamObject(); s.set_data(data)
    for k, v in kw.items(): s[NameObject("/" + k)] = v
    return w._add_object(s)

def hostile():
    buf = io.BytesIO(); c = canvas.Canvas(buf, pagesize=letter); c.drawString(40, 750, "x"); c.showPage(); c.drawString(40, 750, "x"); c.showPage(); c.save()
    w = PdfWriter(clone_from=PdfReader(buf))
    N = NameObject
    helv = w._add_object(DictionaryObject({N("/Type"): N("/Font"), N("/Subtype"): N("/Type1"), N("/BaseFont"): N("/Helvetica"), N("/Encoding"): N("/WinAnsiEncoding")}))
    only = w._add_object(DictionaryObject({N("/Type"): N("/Font"), N("/Subtype"): N("/Type1"), N("/BaseFont"): N("/Times-Roman")}))
    fonts = DictionaryObject({N("/F1"): helv, N("/Secret"): only})
    inner = stream(w, b"BT /F1 10 Tf 0 0 Td (Inner: Jordan Sample) Tj ET", Type=N("/XObject"), Subtype=N("/Form"),
        BBox=ArrayObject([NumberObject(x) for x in (0, -10, 300, 20)]), Resources=DictionaryObject({N("/Font"): fonts}))
    outer = stream(w, b"q 0 1 -1 0 560 300 cm /In Do Q q 1 0 0 1 40 460 cm /In Do Q", Type=N("/XObject"), Subtype=N("/Form"),
        BBox=ArrayObject([NumberObject(x) for x in (0, 0, 612, 792)]), Resources=DictionaryObject({N("/XObject"): DictionaryObject({N("/In"): inner})}))
    ocg = w._add_object(DictionaryObject({N("/Type"): N("/OCG"), N("/Name"): TextStringObject("Jordan Sample layer")}))
    hiddenform = stream(w, b"BT /F1 10 Tf 40 200 Td (Hidden form Jordan Sample) Tj ET", Type=N("/XObject"), Subtype=N("/Form"),
        BBox=ArrayObject([NumberObject(x) for x in (0, 0, 612, 792)]), Resources=DictionaryObject({N("/Font"): fonts}), OC=ocg)
    w._root_object[N("/OCProperties")] = DictionaryObject({N("/OCGs"): ArrayObject([ocg]), N("/D"): DictionaryObject({N("/OFF"): ArrayObject([ocg])})})
    body = b"""
% comment: Jordan Sample 219-09-9999
BT /F1 12 Tf 40 740 Td (Plain Jordan Sample here) Tj ET
BT /F1 12 Tf 40 720 Td [(K) 20 (erned Jor) -30 (d) 15 (an Sam) 40 (ple end 4,310.22)] TJ ET
BT /F1 12 Tf 14 TL 40 700 Td (Quote op) Tj (Jordan Sample) ' 2 1 (Alex R Sample) " ET
BT /F1 12 Tf 1 0 0 1 40 650 Tm (J) Tj (o) Tj (r) Tj (d) Tj (a) Tj (n) Tj ( ) Tj (S) Tj (a) Tj (m) Tj (p) Tj (l) Tj (e) Tj ( tail stays) Tj ET
/Span << /ActualText (Jordan Sample) /Alt (Jordan Sample) >> BDC BT /F1 12 Tf 40 630 Td (Spanned text) Tj ET EMC
/OC /MC0 BDC BT /F1 12 Tf 40 610 Td (Hidden layer Jordan Sample) Tj ET EMC
BT /F1 12 Tf 40 -200 Td (Offpage Jordan Sample) Tj ET
BT 3 Tr /F1 12 Tf 40 590 Td (Invisible Jordan Sample) Tj 0 Tr ET
1 1 1 rg BT /F1 12 Tf 40 570 Td (White Jordan Sample) Tj ET 0 g
BT /F1 0.5 Tf 40 560 Td (Tiny Jordan Sample) Tj ET
BT /Secret 12 Tf 40 540 Td (Jordan Sample) Tj ET
BT /F1 12 Tf 50 Tz 3 Tc 40 520 Td (Spaced Jordan Sample kept) Tj 0 Tc 100 Tz ET
BT /F1 12 Tf 40 500 Td (Twice Jordan Sample) Tj ET BT /F1 12 Tf 40.2 500 Td (Twice Jordan Sample) Tj ET
(Jordan Sample) 2 w
BT /F1 12 Tf 0 12 -12 0 590 600 Tm (Up Jordan Sample) Tj ET
BT /F1 12 Tf 40 480 Td <4A6F7264616E2053616D706C65> Tj ET
/Ou Do /Hf Do
q 100 0 0 40 40 300 cm BI /W 8 /H 2 /BPC 8 /CS /G ID 0123456789abcdef EI Q
0 0 m 10 10 l S
"""
    content = stream(w, body)
    for i, p in enumerate(w.pages):
        p[N("/Contents")] = content
        p[N("/Resources")] = DictionaryObject({N("/Font"): fonts, N("/XObject"): DictionaryObject({N("/Ou"): outer, N("/Hf"): hiddenform}), N("/Properties"): DictionaryObject({N("/MC0"): ocg})})
        p[N("/PieceInfo")] = DictionaryObject({N("/App"): DictionaryObject({N("/Private"): TextStringObject("Jordan Sample")})})
    annots = ArrayObject()
    for d in [
        {"/Subtype": N("/Text"), "/Contents": TextStringObject("Note about Jordan Sample")},
        {"/Subtype": N("/Link"), "/A": DictionaryObject({N("/S"): N("/URI"), N("/URI"): TextStringObject("mailto:jordan.sample@example.com")})},
        {"/Subtype": N("/FreeText"), "/Contents": TextStringObject("Jordan Sample"), "/AP": DictionaryObject({N("/N"): stream(w, b"BT /F1 10 Tf 2 4 Td (Typed Jordan Sample) Tj ET", Subtype=N("/Form"), BBox=ArrayObject([NumberObject(x) for x in (0, 0, 160, 16)]), Resources=DictionaryObject({N("/Font"): fonts}))})},
        {"/Subtype": N("/Popup")},
    ]:
        a = DictionaryObject({N("/Type"): N("/Annot"), N("/Rect"): ArrayObject([NumberObject(x) for x in (300, 400, 460, 416)]), N("/F"): NumberObject(4)})
        for k, v in d.items(): a[N(k)] = v
        annots.append(w._add_object(a))
    w.pages[0][N("/Annots")] = annots
    w.add_attachment("jordan.txt", b"Jordan Sample 219-09-9999")
    w.add_outline_item("Return of Jordan Sample", 0)
    w._root_object[N("/OpenAction")] = DictionaryObject({N("/S"): N("/JavaScript"), N("/JS"): TextStringObject("app.alert('Jordan Sample')")})
    w.add_metadata({"/Author": "Jordan Sample", "/Title": "Jordan Sample 2024"})
    b = io.BytesIO(); w.write(b)
    # An edit on top, with the earlier version still inside.
    w2 = PdfWriter(io.BytesIO(b.getvalue()), incremental=True); w2.add_metadata({"/Subject": "Edited Jordan Sample"}); w2.write(str(OUT / "hostile.pdf"))

# ---------------------------------------------------------------- scans
# Mac, Windows, Linux.
FONTS = ["/System/Library/Fonts/Supplemental/Arial.ttf", "C:/Windows/Fonts/arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]
def font_file():
    for p in FONTS:
        if Path(p).exists(): return p
    raise SystemExit("No font for the made-up files: " + ", ".join(FONTS))

def font(size):
    return ImageFont.truetype(font_file(), size)

def scan_image(mode="L"):
    random.seed(7)
    im = Image.new("L", (1700, 2200), 252); d = ImageDraw.Draw(im)
    def t(x, y, s, size=34): d.text((x, y), s, font=font(size), fill=25)
    t(120, 120, "Form W-2 Wage and Tax Statement 2024", 44)
    t(120, 220, "a Employee's social security number", 24); t(120, 252, "219-09-9999")
    t(120, 330, "b Employer identification number (EIN)", 24); t(120, 362, "12-3456789")
    t(120, 440, "c Employer's name, address, and ZIP code", 24); t(120, 472, "Gull Point Pilots Inc"); t(120, 516, "77 Wharf Road"); t(120, 560, "Springfield, IL 62701")
    t(120, 650, "e Employee's first name and initial", 24); t(120, 682, "Jordan Q"); t(620, 650, "Last name", 24); t(620, 682, "Sample")
    t(120, 760, "f Employee's address and ZIP code", 24); t(120, 792, "1234 N Elm Street Apt 5B"); t(120, 836, "Springfield, IL 62704")
    t(1000, 220, "1 Wages, tips, other compensation", 24); t(1000, 252, "94281.00")
    t(1000, 330, "2 Federal income tax withheld", 24); t(1000, 362, "12118.00")
    pts = [(160 + i * 6, 1300 + 40 * __import__("math").sin(i / 3) * (1 - i / 70)) for i in range(60)]
    d.line(pts, fill=20, width=5); d.line((120, 1370, 800, 1370), fill=30, width=2); t(120, 1380, "Your signature", 24)
    im = im.rotate(0.6, expand=False, fillcolor=252, resample=Image.BICUBIC)
    im = im.filter(ImageFilter.GaussianBlur(0.6))
    px = im.load()
    for _ in range(9000): px[random.randrange(1700), random.randrange(2200)] = random.randrange(150, 255)
    return im

def scans():
    im = scan_image(); im.save(OUT / "scan.jpg", quality=85, exif=b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x3b\0\x02\0\0\0\x0eJordan Sample\0")
    c = canvas.Canvas(str(OUT / "scan_jpeg.pdf"), pagesize=letter); c.drawImage(str(OUT / "scan.jpg"), 0, 0, 612, 792); c.showPage(); c.save()
    im.convert("1").save(OUT / "scan_g4.pdf", resolution=200)           # fax compression
    # Strips, upside down on the page, with an invisible text layer.
    c = canvas.Canvas(str(OUT / "scan_strips.pdf"), pagesize=letter); c.setPageRotation(180)
    c.saveState(); c.translate(612, 792); c.rotate(180)
    from reportlab.lib.utils import ImageReader
    for i in range(11):
        s = im.crop((0, i * 200, 1700, (i + 1) * 200)); c.drawImage(ImageReader(s), 0, 792 - (i + 1) * 72, 612, 72)
    t = c.beginText(); t.setTextRenderMode(3); t.setFont("Helvetica", 12)
    t.setTextOrigin(120 * .36, 792 - 284 * .36); t.textOut("219-09-9999"); t.setTextOrigin(120 * .36, 792 - 714 * .36); t.textOut("Jordan Q"); c.drawText(t)
    c.restoreState(); c.showPage(); c.save()

def rotated():
    c = canvas.Canvas(str(OUT / "rotated.pdf"), pagesize=letter)
    for r in (0, 90, 180, 270):
        c.setPageRotation(r); form_1040(c); c.showPage()
    c.save()
    w = PdfWriter(clone_from=str(OUT / "rotated.pdf"))
    for p in w.pages:
        p[NameObject("/CropBox")] = ArrayObject([NumberObject(x) for x in (20, 280, 600, 780)])
    w.write(str(OUT / "rotated.pdf"))

def type0():
    from fpdf import FPDF
    p = FPDF(format="letter"); p.add_page()
    p.add_font("A", fname=font_file()); p.set_font("A", size=12)
    p.text(20, 20, "Employee: Jordan Sample, SSN 219-09-9999, wages 94,281.00")
    p.text(20, 30, "Zoë Müller-O’Neil lives at 77 Wharf Road, Springfield, IL 62701")
    p.set_xy(20, 40); p.multi_cell(80, 6, "A long paragraph that mentions the taxpayer Jordan Q. Sample across a line break, and then Jordan Sample again at the end of it, with 4,310.22 in it.")
    p.output(str(OUT / "type0.pdf"))

def unsupported():
    b = (OUT / "type0.pdf").read_bytes()
    w = PdfWriter(clone_from=io.BytesIO(b))
    for o in w._objects:
        if isinstance(o, DictionaryObject) and o.get("/Encoding") == "/Identity-H": o[NameObject("/Encoding")] = NameObject("/UniJIS-UTF16-H")
    w.write(str(OUT / "unsupported.pdf"))

def encrypted():
    w = PdfWriter(clone_from=str(OUT / "flat.pdf")); w.encrypt("open sesame", algorithm="AES-256"); w.write(str(OUT / "encrypted.pdf"))
    w = PdfWriter(clone_from=str(OUT / "flat.pdf")); w.encrypt("", "owner", algorithm="AES-128"); w.write(str(OUT / "restricted.pdf"))

for f in (flat, short_name, grid, empty, acroform, hostile, scans, rotated, type0, unsupported, encrypted): f()
print(*sorted(p.name for p in OUT.iterdir()))
