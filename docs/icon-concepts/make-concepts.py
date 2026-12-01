"""Draws the Roberto concepts over Rupert's owl: python make.py <out-dir>"""
import base64,sys,os
from playwright.sync_api import sync_playwright
OUT=sys.argv[1]
IMG="data:image/png;base64,"+base64.b64encode(open(os.path.dirname(os.path.abspath(__file__))+"/../../../Rupert/docs/icon-concepts/rupert-owl-wireframe-glasses.png","rb").read()).decode()
TILE='M382 116H866A268 268 0 0 1 1134 384V874A268 268 0 0 1 866 1142H382A268 268 0 0 1 114 874V384A268 268 0 0 1 382 116Z'
OWL='M318 237C345 280 420 320 500 314C545 302 585 298 627 298C669 298 709 302 753 314C834 320 907 280 934 237C962 275 974 340 964 415C1000 470 1018 530 1017 590C1014 660 995 720 958 770C1020 800 1068 910 1070 1040V1160H172V1040C176 910 222 800 290 770C255 720 234 660 231 590C230 530 250 470 286 415C276 340 288 275 318 237Z'
BEAK='M627 640C655 640 668 650 667 664C664 692 645 733 627 733C609 733 590 692 587 664C586 650 600 640 627 640Z'
DEFS=f'''<defs>
<clipPath id="tile"><path d="{TILE}"/></clipPath><clipPath id="beak"><path d="{BEAK}"/></clipPath>
<mask id="bg"><rect width="1254" height="1254" fill="#fff"/><path d="{OWL}" fill="#000" stroke="#000" stroke-width="3" filter="url(#soft)"/></mask><filter id="soft"><feGaussianBlur stdDeviation="1.6"/></filter><clipPath id="wings"><path d="M339 762C430 765 472 840 470 915C465 1000 400 1090 369 1150H160V1040C176 910 240 760 339 762ZM915 762C824 765 782 840 784 915C789 1000 854 1090 885 1150H1094V1040C1078 910 1014 760 915 762Z"/></clipPath>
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
coat='''<g clip-path="url(#tile)"><g filter="url(#sh)"><g filter="url(#grain)"><path d="M372 1170L420 1000C470 900 480 860 474 830L627 985L780 830C774 860 784 900 834 1000L882 1170Z" fill="url(#coat)"/><path d="M627 985V1170" stroke="#7b5528" stroke-width="5"/></g></g>
<g filter="url(#sh)"><g filter="url(#grain)"><path d="M346 736C384 776 430 796 476 806L627 985C606 1032 584 1066 552 1096C470 1030 372 900 346 736Z" fill="url(#coat2)"/><path d="M908 736C870 776 824 796 778 806L627 985C648 1032 670 1066 702 1096C784 1030 882 900 908 736Z" fill="url(#coat2)"/><path d="M612 994C594 1030 576 1054 552 1076C478 1010 392 900 364 768M642 994C660 1030 678 1054 702 1076C776 1010 862 900 890 768" fill="none" stroke="#7b5528" stroke-width="4" stroke-dasharray="12 8" opacity=".7"/></g></g>
<g fill="#3b2412"><circle cx="572" cy="1112" r="15"/><circle cx="682" cy="1112" r="15"/></g></g>'''
bar='''<circle cx="466" cy="619" r="121" fill="#ecd8bb"/><circle cx="783" cy="619" r="121" fill="#ecd8bb"/><path d="M339 560C360 515 420 490 480 500L575 560ZM910 560C889 515 829 490 769 500L674 560Z" fill="#d9bd98"/><g filter="url(#sh)"><path d="M236 558C260 576 285 586 320 590M1012 558C990 576 965 586 930 590" fill="none" stroke="#0b0b0e" stroke-width="24" stroke-linecap="round"/><path d="M300 516H954Q968 516 968 530V706Q968 720 954 720H716Q700 720 694 704L676 640Q668 622 627 622Q586 622 578 640L560 704Q554 720 538 720H300Q286 720 286 706V530Q286 516 300 516Z" fill="#0a0a0d"/><path d="M286 550V530Q286 516 300 516H954Q968 516 968 530V550Z" fill="#26262d"/><path d="M318 690L440 566H500L378 690ZM404 690L526 566H546L424 690ZM752 690L874 566H914L792 690Z" fill="#fff" opacity=".12"/></g>'''
doc='''<g clip-path="url(#tile)"><g filter="url(#sh)" transform="rotate(-4 627 1030)"><path d="M400 905H854V1240H400Z" fill="url(#paper)"/><g fill="#b9a68c"><rect x="486" y="940" width="120" height="17" rx="8"/><rect x="486" y="1042" width="84" height="17" rx="8"/><rect x="700" y="1042" width="68" height="17" rx="8"/><rect x="486" y="1092" width="180" height="17" rx="8"/></g><g fill="#0a0a0d"><rect x="486" y="980" width="282" height="36" rx="3"/><rect x="584" y="1034" width="102" height="32" rx="3"/><rect x="682" y="1084" width="86" height="32" rx="3"/></g></g>
<g filter="url(#sh2)"><image href="IMGREF" width="1254" height="1254" clip-path="url(#wings)"/></g></g>'''.replace('IMGREF',IMG)
pencil='''<g filter="url(#sh2)"><g filter="url(#grain)"><path d="M627 748C590 736 520 752 452 806C520 800 590 792 627 772C664 792 734 800 802 806C734 752 664 736 627 748Z" fill="url(#must)"/></g></g>'''
def groucho():
    l=lambda x:f'<rect x="{x-132}" y="506" width="264" height="226" rx="92" fill="url(#lens)" stroke="#0c0a0a" stroke-width="30"/><path d="M{x-92} 590C{x-84} 558 {x-56} 542 {x-16} 538C{x-46} 556 {x-66} 580 {x-70} 606Z" fill="#fff" opacity=".5"/>'
    g=f'<g filter="url(#sh)"><path d="M336 588C300 592 262 580 236 552M918 588C952 592 988 580 1014 552" fill="none" stroke="#0c0a0a" stroke-width="28" stroke-linecap="round"/><path d="M580 606C600 584 654 584 674 606" stroke="#0c0a0a" stroke-width="30" fill="none"/>{l(466)}{l(786)}</g>'
    b='M596 500C560 440 450 396 318 430C292 438 284 466 306 480C290 496 306 516 330 508C420 480 520 500 590 530Z'
    brows=f'<g filter="url(#sh)"><g filter="url(#grain)"><path d="{b}" fill="url(#must)"/><path d="{b}" fill="url(#must)" transform="matrix(-1 0 0 1 1254 0)"/></g></g>'
    m='M627 752C580 730 500 748 452 800C432 824 430 846 444 858C452 850 462 846 470 850C474 866 482 872 494 870C500 860 510 856 520 860C526 872 538 876 550 868C556 858 566 856 576 860C586 868 600 866 606 854L627 830Z'
    mus=f'<g filter="url(#sh)"><g filter="url(#grain)"><path d="{m}" fill="url(#must)"/><path d="{m}" fill="url(#must)" transform="matrix(-1 0 0 1 1254 0)"/></g></g>'
    return g+brows+mus+beak
C={
 'a-agent':('The agent','Fedora, round dark glasses, handlebar mustache, trench coat',base('#0b5d66')+coat+round_shades()+handlebar(8,.92)+beak+fedora),
 'b-stripe':('The stripe','Redaction-bar glasses, pencil mustache, a blacked-out page',base('#2b3a55')+bar+pencil+beak+doc),
 'c-novelty':('The novelty shop','Thick dark glasses, false brows, bushy mustache',base('#7a1f2b')+groucho()),
 'rupert':('Rupert','',base(None)),
}
def svg(body,vb="114 116 1020 1026"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" preserveAspectRatio="none">{DEFS}<g clip-path="url(#tile)" style="isolation:isolate">{body}</g></svg>'
with sync_playwright() as p:
    br=p.chromium.launch(channel="chrome")
    for k,(n,d,b) in C.items():
        pg=br.new_page(viewport={"width":1024,"height":1024})
        pg.set_content(f'<style>html,body{{margin:0;background:transparent}}div{{position:absolute;left:100px;top:100px;width:824px;height:824px;filter:drop-shadow(0 10px 12px #0005)}}svg{{width:100%;height:100%;display:block}}</style><div>{svg(b)}</div>'); pg.wait_for_timeout(400)
        pg.screenshot(path=f"{OUT}/{k}.png",omit_background=True); pg.close()
    u=lambda k:"data:image/png;base64,"+base64.b64encode(open(f"{OUT}/{k}.png","rb").read()).decode()
    cols=''.join(f'''<section><img class=big src="{u(k)}"><h2>{k[0].upper()}. {n}</h2><p>{d}</p><div class=s>{"".join(f'<img src="{u(k)}" style="width:{s}px">' for s in (128,64,32,16))}</div><div class=l><img src="{u(k)}"><div><b>Roberto</b><i>keeps your secrets</i></div></div><div class="l dk"><img src="{u('rupert')}"><img src="{u(k)}"><span>side by side</span></div></section>''' for k,(n,d,b) in C.items() if k!='rupert')
    pg=br.new_page(viewport={"width":1500,"height":860})
    pg.set_content(f'''<style>body{{margin:0;padding:24px;background:#f1ede6;font:15px -apple-system;color:#2a1a10;display:grid;grid-template-columns:repeat(3,1fr);gap:24px}}section{{background:#fff;border-radius:16px;padding:16px;text-align:center}}.big{{width:400px}}h2{{margin:0}}p{{margin:4px 0 8px;color:#6b5a4c}}.s{{display:flex;gap:18px;align-items:center;justify-content:center;height:130px}}.l{{display:flex;gap:12px;align-items:center;justify-content:center;margin-top:8px;text-align:left}}.l img{{width:96px}}b{{font:600 38px Georgia,serif;display:block}}i{{color:#6b5a4c}}.dk{{background:#1d2733;border-radius:12px;color:#aab}}</style>{cols}''')
    pg.wait_for_timeout(600); pg.screenshot(path=f"{OUT}/sheet.png",full_page=True); br.close()
