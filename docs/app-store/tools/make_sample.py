"""Makes the document on the website's and the App Store's pictures. Everyone and everything in it is made up.

Run: uv run --no-project --with reportlab python docs/app-store/tools/make_sample.py out.pdf
"""
import sys
from reportlab.pdfgen import canvas
from reportlab.lib.pagesizes import letter
from reportlab.lib.colors import HexColor

INK, QUIET, LINE, BAND = HexColor("#1d2a2b"), HexColor("#5a6b6c"), HexColor("#b9cbc9"), HexColor("#e7f0ee")
c = canvas.Canvas(sys.argv[1], pagesize=letter)
c.setTitle("Rental application")

def box(x, y, w, label, value):
    c.setStrokeColor(LINE); c.setLineWidth(.7); c.roundRect(x, y, w, 34, 3)
    c.setFillColor(QUIET); c.setFont("Helvetica", 7); c.drawString(x + 7, y + 23, label)
    c.setFillColor(INK); c.setFont("Helvetica", 11); c.drawString(x + 7, y + 8, value)

def head(y, s):
    c.setFillColor(BAND); c.rect(48, y - 6, 516, 20, stroke=0, fill=1)
    c.setFillColor(INK); c.setFont("Helvetica-Bold", 10); c.drawString(55, y, s)

c.setFillColor(INK); c.setFont("Helvetica-Bold", 20); c.drawString(48, 728, "Rental application")
c.setFillColor(QUIET); c.setFont("Helvetica", 9.5); c.drawString(48, 712, "Everyone and everything on this form is made up.")

head(682, "1  Applicant")
box(48, 634, 168, "Your first name and middle initial", "Jordan Q")
box(222, 634, 168, "Last name", "Sample")
box(396, 634, 168, "Your social security number", "219-09-9999")
box(48, 594, 342, "Home address (number and street)", "1234 N Elm Street Apt 5B")
box(396, 594, 168, "Date of birth", "04/17/1986")
box(48, 554, 168, "City, state and ZIP code", "Springfield, IL 62704")
box(222, 554, 168, "Phone no.", "(217) 555-0143")
box(396, 554, 168, "Email address", "jordan@example.com")

head(522, "2  Employment and income")
box(48, 474, 342, "Employer's name", "Harbor Pilot Services LLC")
box(396, 474, 168, "Gross income per year", "$94,281.00")
box(48, 434, 168, "Routing number", "021000021")
box(222, 434, 168, "Account number", "00048213377")
box(396, 434, 168, "Average balance", "$6,120.44")

head(402, "3  Letter of reference")
c.setFillColor(INK); c.setFont("Times-Roman", 12)
for i, s in enumerate([
    "To whom it may concern,",
    "",
    "Jordan Q Sample rented the apartment at 1234 N Elm Street Apt 5B from us for four",
    "years. The rent, $1,480.00, was always paid on time. Mr. Sample kept the place in",
    "good order, and we would gladly rent to Jordan Sample again.",
    "",
    "Questions? (217) 555-0143, jordan@example.com",
]):
    c.drawString(48, 374 - i * 17, s)
c.showPage(); c.save()
