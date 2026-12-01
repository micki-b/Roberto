"""Draws Roberto's icon, and the owl alone, over Rupert's owl: python make-icon.py <out-dir>

Rupert's repository must be next to this one. Needs Playwright and Chrome."""
import base64,sys,os
from playwright.sync_api import sync_playwright
OUT=sys.argv[1]
IMG="data:image/png;base64,"+base64.b64encode(open(os.path.dirname(os.path.abspath(__file__))+"/../../../Rupert/docs/icon-concepts/rupert-owl-wireframe-glasses.png","rb").read()).decode()
TILE='M344 116H904A230 230 0 0 1 1134 346V912A230 230 0 0 1 904 1142H344A230 230 0 0 1 114 912V346A230 230 0 0 1 344 116Z'
OWL='M318 237C345 280 420 320 500 314C545 302 585 298 627 298C669 298 709 302 753 314C834 320 907 280 934 237C962 275 974 340 964 415C1000 470 1018 530 1017 590C1014 660 995 720 958 770C1020 800 1068 910 1070 1040V1160H172V1040C176 910 222 800 290 770C255 720 234 660 231 590C230 530 250 470 286 415C276 340 288 275 318 237Z'
BEAK='M627 640C655 640 668 650 667 664C664 692 645 733 627 733C609 733 590 692 587 664C586 650 600 640 627 640Z'
DEFS=f'''<defs>
<clipPath id="tile"><path d="{TILE}"/></clipPath><clipPath id="beak"><path d="{BEAK}"/></clipPath>
<mask id="bg"><rect width="1254" height="1254" fill="#fff"/><path d="{OWL}" fill="#000" stroke="#000" stroke-width="3" filter="url(#soft)"/></mask><filter id="soft"><feGaussianBlur stdDeviation="1.6"/></filter><clipPath id="big"><rect width="1254" height="1254"/></clipPath><clipPath id="wings"><path d="M339 762C430 765 472 840 470 915C465 1000 400 1090 369 1150H160V1040C176 910 240 760 339 762ZM915 762C824 765 782 840 784 915C789 1000 854 1090 885 1150H1094V1040C1078 910 1014 760 915 762Z"/></clipPath>
<filter id="sh" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="10" stdDeviation="10" flood-color="#1a0b04" flood-opacity=".55"/></filter>
<filter id="sh2" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="5" stdDeviation="5" flood-color="#1a0b04" flood-opacity=".5"/></filter>
<filter id="grain" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB"><feTurbulence type="fractalNoise" baseFrequency=".75" numOctaves="3" seed="4"/><feColorMatrix values="0 0 0 0 .75  0 0 0 0 .62  0 0 0 0 .5  0.5 0 0 0 -.16"/><feComposite in2="SourceGraphic" operator="in" result="n"/><feBlend in="SourceGraphic" in2="n" mode="soft-light"/></filter>
<linearGradient id="lens" x1="0" y1="0" x2=".7" y2="1"><stop offset="0" stop-color="#3c3a42"/><stop offset=".45" stop-color="#141318"/><stop offset="1" stop-color="#050507"/></linearGradient>
<linearGradient id="hat" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4a4a55"/><stop offset="1" stop-color="#26262e"/></linearGradient>
<linearGradient id="brim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3f3f4a"/><stop offset="1" stop-color="#1b1b21"/></linearGradient>
<linearGradient id="must" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#56301a"/><stop offset="1" stop-color="#241006"/></linearGradient>
<linearGradient id="coat" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#d8b27a"/><stop offset="1" stop-color="#a3763f"/></linearGradient>
<linearGradient id="coat2" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#e9c891"/><stop offset="1" stop-color="#b98a50"/></linearGradient>
<linearGradient id="paper" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fffaf0"/><stop offset="1" stop-color="#e8d9c0"/></linearGradient>
</defs>'''
def base(color):
    return (f'<image href="{IMG}" width="1254" height="1254"/>'+(f'<path d="{TILE}" fill="{color}" mask="url(#bg)" style="mix-blend-mode:color"/><path d="{TILE}" fill="{color}" mask="url(#bg)" opacity=".35" style="mix-blend-mode:screen"/>' if color else ''))
beak=f'<g filter="url(#sh2)"><image href="{IMG}" width="1254" height="1254" clip-path="url(#beak)"/></g>'
def round_shades():
    l=lambda x:f'''<circle cx="{x}" cy="619" r="119" fill="url(#lens)" stroke="#17120f" stroke-width="13"/><circle cx="{x}" cy="619" r="113" fill="none" stroke="#8d6a4c" stroke-width="3" opacity=".8"/>
<path d="M{x-84} 590C{x-76} 552 {x-46} 530 {x-10} 526C{x-40} 545 {x-58} 570 {x-64} 600Z" fill="#fff" opacity=".5"/><path d="M{x+58} 678C{x+74} 662 {x+82} 646 {x+86} 628" stroke="#fff" stroke-width="9" stroke-linecap="round" fill="none" opacity=".2"/>'''
    return f'<g filter="url(#sh)"><path d="M575 600C590 578 660 578 677 600" stroke="#17120f" stroke-width="16" fill="none"/><path d="M349 605C300 598 262 580 234 556M900 605C950 598 990 580 1014 556" stroke="#17120f" stroke-width="13" fill="none" stroke-linecap="round"/>{l(466)}{l(783)}</g>'
def handlebar(dy=0,k=1):
    h='M627 742C600 716 545 722 512 752C480 780 436 786 410 756C398 740 402 718 420 716C396 700 366 722 372 762C382 826 470 852 540 826C580 812 610 800 627 786Z'
    strands='M600 752C560 748 530 790 470 808M612 766C575 776 545 806 495 818M585 742C545 742 520 776 460 792'
    side=f'<path d="{h}" fill="url(#must)"/><path d="{strands}" stroke="#7d4f31" stroke-width="5" fill="none" opacity=".55" stroke-linecap="round"/>'
    return f'<g filter="url(#sh)" transform="translate(627 {760+dy}) scale({k}) translate(-627 -760)"><g filter="url(#grain)">{side}<g transform="matrix(-1 0 0 1 1254 0)">{side}</g></g></g>'
fedora='''<g filter="url(#sh)" transform="rotate(-4 627 300)"><g filter="url(#grain)"><path d="M418 336C420 250 440 168 500 160C548 154 580 184 627 182C674 184 706 154 754 160C814 168 834 250 836 336Z" fill="url(#hat)"/><path d="M627 182C612 210 606 240 610 262" stroke="#17171c" stroke-width="9" fill="none" opacity=".55" stroke-linecap="round"/><path d="M412 360L424 272C540 296 714 296 830 272L842 360Z" fill="#0d0d11"/><path d="M424 272C540 296 714 296 830 272" stroke="#62626f" stroke-width="3" fill="none" opacity=".5"/>
<path d="M222 356C290 322 360 312 418 326C540 352 714 352 836 326C894 312 964 322 1032 356C1010 392 900 412 836 404C714 392 540 392 418 404C354 412 244 392 222 356Z" fill="url(#brim)"/><path d="M222 356C290 322 360 312 418 326C540 352 714 352 836 326C894 312 964 322 1032 356" stroke="#70707e" stroke-width="5" fill="none" opacity=".7"/></g></g>'''
page='''<g clip-path="url(#big)"><g filter="url(#sh2)" transform="rotate(-3 627 1030)"><path d="M448 884H806V1260H448Z" fill="url(#paper)"/><g fill="#b9a68c"><rect x="530" y="1078" width="62" height="18" rx="9"/><rect x="664" y="1078" width="56" height="18" rx="9"/><rect x="530" y="1130" width="120" height="18" rx="9"/><rect x="544" y="924" width="112" height="18" rx="9"/></g><g fill="#0a0a0d"><rect x="530" y="968" width="196" height="42" rx="3"/><rect x="530" y="1022" width="92" height="36" rx="3"/><rect x="636" y="1022" width="90" height="36" rx="3"/><rect x="600" y="1068" width="54" height="36" rx="3"/><rect x="660" y="1120" width="66" height="36" rx="3"/></g></g></g>'''
def coat():
    panel='M346 800C372 900 372 1000 340 1200H506L520 985L470 806Z'
    lapel='M346 736C384 776 430 796 476 806C484 880 500 944 526 1000C496 1046 468 1068 430 1086C384 1000 350 880 346 736Z'
    stitch='M512 1002C488 1038 464 1054 436 1068C396 990 368 886 362 766'
    side=f'<g filter="url(#sh)"><g filter="url(#grain)"><path d="{panel}" fill="url(#coat)"/></g></g><g filter="url(#sh)"><g filter="url(#grain)"><path d="{lapel}" fill="url(#coat2)"/><path d="{stitch}" fill="none" stroke="#7b5528" stroke-width="4" stroke-dasharray="12 8" opacity=".7"/></g></g>'
    return f'<g clip-path="url(#big)">{side}<g transform="matrix(-1 0 0 1 1254 0)">{side}</g></g>'
ZOOM='translate(624 629) scale(1.045) translate(-624 -629)'
BIG=base('#0b5d66')+page+coat()+round_shades()+handlebar(8,.92)+beak+fedora
# For 16 and 32 px: no coat or page, closer, with a bigger mustache.
SMALL=base('#0b5d66')+round_shades()+handlebar(26,1.18)+beak+fedora
def svg(body,zoom):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="114 116 1020 1026" preserveAspectRatio="none">{DEFS}<g clip-path="url(#tile)"><g style="isolation:isolate" transform="{zoom}">{body}</g></g></svg>'
# The owl alone, faded at the bottom, for the welcome screen. The clip keeps out the picture's light corners.
def owl_svg():
    defs=f'''<defs><clipPath id="inside"><path d="M0 0H1254V912H1126A222 222 0 0 1 904 1134H344A222 222 0 0 1 122 912H0Z"/></clipPath><mask id="owl" maskUnits="userSpaceOnUse" x="0" y="0" width="1254" height="1254"><path d="{OWL}" fill="#fff" filter="url(#soft)"/></mask>
<linearGradient id="fade" gradientUnits="userSpaceOnUse" x1="0" y1="1010" x2="0" y2="1138"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>
<mask id="faded" maskUnits="userSpaceOnUse" x="0" y="0" width="1254" height="1254"><rect width="1254" height="1254" fill="url(#fade)"/></mask></defs>'''
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="120 130 1010 1040">{DEFS}{defs}<g mask="url(#faded)" clip-path="url(#inside)"><g style="isolation:isolate"><g mask="url(#owl)"><image href="{IMG}" width="1254" height="1254"/></g>{page}{coat()}{round_shades()}{handlebar(8,.92)}{beak}{fedora}</g></g></svg>'
CLOSE='translate(624 629) scale(1.22) translate(-624 -560)'
with sync_playwright() as p:
    br=p.chromium.launch(channel="chrome")
    for name,body,zoom,inset in (('roberto-icon-1024',BIG,ZOOM,100),('roberto-icon-small-1024',SMALL,CLOSE,40)):
        pg=br.new_page(viewport={"width":1024,"height":1024})
        pg.set_content(f'<style>html,body{{margin:0;background:transparent}}div{{position:absolute;inset:{inset}px;filter:drop-shadow(0 10px 12px #0005)}}svg{{width:100%;height:100%;display:block}}</style><div>{svg(body,zoom)}</div>')
        pg.wait_for_timeout(500); pg.screenshot(path=f"{OUT}/{name}.png",omit_background=True); pg.close()
    pg=br.new_page(viewport={"width":428,"height":440})
    pg.set_content(f'<style>html,body{{margin:0;background:transparent}}svg{{width:428px;height:440px;display:block}}</style>{owl_svg()}')
    pg.wait_for_timeout(500); pg.screenshot(path=f"{OUT}/roberto-owl.png",omit_background=True); pg.close()
    br.close()
