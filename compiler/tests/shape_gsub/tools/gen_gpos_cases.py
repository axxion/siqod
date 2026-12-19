#!/usr/bin/env python3
"""Makes `gpos_fonts.txt` and `gpos_cases.txt` of the package `compiler/tests/shape_gsub` (the made fonts and the numbers a reference shaper gives for them; the test is `src/gpos_cases.sq`).
Ten small TrueType fonts are built from feature-file text by a font-making library, so that the encoder is not the one of `std.ot`: pair adjustment of both formats, single adjustment, every ValueRecord bit, extension
lookups, cursive attachment with and without the flag `RightToLeft`, mark to base with the three anchor formats, mark to ligature, mark to mark with a mark filtering set and a mark attachment type, contexts with nested
lookups, lookups in an order that makes a mark attach before the glyph it hangs on, a font without `GDEF`, two fonts for left-to-right Latin runs (with and without the flag `RightToLeft` on the cursive lookup), a feature (`ss01`) in
`GSUB` and `GPOS` that a run can switch on. For each font seeded texts (fixed ones first) are shaped right to left, script `arab`, cluster level 0 (the Latin ones left to right, script `latn`), with the
default features and with `curs`, `kern`, `mark`, `mkmk` switched off in turn. Needs the Python packages of the font library and of the binding of the reference shaper (not part of the repository's tests: the two data
files are checked in and the Siqod test reads them). Usage: gen_gpos_cases.py DIR  (DIR is the package folder; the output is the same on every run)."""
import io
import random
import base64
import sys
from fontTools.fontBuilder import FontBuilder
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.pens.ttGlyphPen import TTGlyphPen
import uharfbuzz as hb

BASE = [("space",0x20,300),("zwnj",0x200C,0),("zwj",0x200D,0),("A",0x41,600),("V",0x56,620),
        ("beh",0x628,600),("alef",0x627,300),("lam",0x644,420),("meem",0x645,520),("seen",0x633,700),("tatweel",0x640,200)]
MARKS = [("fatha",0x64E),("damma",0x64F),("kasra",0x650),("shadda",0x651),("sukun",0x652)]
FORMS = {  # glyph -> (init, medi, fina) widths
 "beh":(500,420,560),"lam":(380,360,500),"meem":(480,430,540)}
ALEFF = 320
EXTRA = ["lam_alef","lam_alef.fina","seen.head","seen.tail"]

def glyph_list():
    names=[".notdef"]+[n for n,_,_ in BASE]
    for g in FORMS:
        names+= [g+".init",g+".medi",g+".fina"]
    names+=["alef.fina"]+EXTRA+[n for n,_ in MARKS]
    return names
def cmap_of(with_marks=True):
    c={cp:n for n,cp,_ in BASE}
    for n,cp in MARKS: c[cp]=n
    return c
def adv_of():
    a={n:w for n,_,w in BASE}
    for g,(i,m,f) in FORMS.items():
        a[g+".init"]=i;a[g+".medi"]=m;a[g+".fina"]=f
    a["alef.fina"]=ALEFF
    a["lam_alef"]=700;a["lam_alef.fina"]=720;a["seen.head"]=400;a["seen.tail"]=330
    for n,_ in MARKS: a[n]=0
    return a

GSUB = """
@init_src=[beh lam meem];
feature init { sub beh by beh.init; sub lam by lam.init; sub meem by meem.init; } init;
feature medi { sub beh by beh.medi; sub lam by lam.medi; sub meem by meem.medi; } medi;
feature fina { sub beh by beh.fina; sub lam by lam.fina; sub meem by meem.fina; sub alef by alef.fina; } fina;
feature ccmp { sub seen by seen.head seen.tail; } ccmp;
feature ss01 { sub meem.medi by meem.fina; } ss01;
feature rlig {
 lookup LIG { lookupflag IgnoreMarks;
  sub lam.init alef.fina by lam_alef;
  sub lam.medi alef.fina by lam_alef.fina;
 } LIG;
} rlig;
"""
BASES_ALL="beh beh.init beh.medi beh.fina lam lam.init lam.medi lam.fina meem meem.init meem.medi meem.fina alef alef.fina space A V seen seen.head seen.tail tatweel zwj zwnj"
def gdef(extra=""):
    marks=" ".join(n for n,_ in MARKS)
    return """
@BASES=[%s];
@LIGS=[lam_alef lam_alef.fina];
@MARKS=[%s];
table GDEF { GlyphClassDef @BASES,@LIGS,@MARKS,; %s } GDEF;
"""%(BASES_ALL,marks,extra)

def build(fea, with_gdef=True, extra_gdef=""):
    names=glyph_list()
    fb=FontBuilder(1000,isTTF=True)
    fb.setupGlyphOrder(names)
    fb.font.recalcTimestamp=False
    fb.setupHead(unitsPerEm=1000,created=0,modified=0)
    fb.setupCharacterMap(cmap_of())
    pen=TTGlyphPen(None)
    pen.moveTo((0,0));pen.lineTo((0,10));pen.lineTo((10,10));pen.closePath()
    g=pen.glyph()
    fb.setupGlyf({n:g for n in names})
    a=adv_of()
    fb.setupHorizontalMetrics({n:(a.get(n,500),0) for n in names})
    fb.setupHorizontalHeader(ascent=800,descent=-200)
    fb.setupNameTable({"familyName":"T","styleName":"R"})
    fb.setupOS2()
    fb.setupPost()
    head="languagesystem DFLT dflt;\nlanguagesystem arab dflt;\n"
    src=head+(gdef(extra_gdef) if with_gdef else "")+GSUB+fea
    addOpenTypeFeaturesFromString(fb.font,src)
    bio=io.BytesIO(); fb.font.save(bio); return bio.getvalue()

# ---- the GPOS of each font ----
FEA_KERN = """
@L=[beh beh.init beh.medi lam lam.init];
@R=[alef alef.fina meem meem.fina A V];
lookup PAIR1 { pos beh.init beh.medi -40; pos beh.medi <10 -5 -20 7> beh.fina <3 4 5 6>; pos A V -80; pos V A <0 0 -60 0>; pos alef.fina space 25;
} PAIR1;
lookup PAIR2 { lookupflag IgnoreMarks; pos @L @R -30; pos [meem meem.init meem.medi] <5 6 -35 8> [beh beh.fina] <1 2 3 0>; } PAIR2;
lookup SINGLE1 { pos tatweel <0 20 0 0>; pos seen.tail 12; } SINGLE1;
lookup SINGLE2 { pos beh.fina <1 2 3 4>; pos meem.fina <0 0 -17 0>; pos lam.fina <-9 0 0 0>; } SINGLE2;
lookup EXT useExtension { pos alef <0 0 0 0>; pos space -11; } EXT;
feature kern { lookup PAIR1; lookup PAIR2; lookup SINGLE1; lookup SINGLE2; lookup EXT; } kern;
feature dist { pos zwj 0; pos alef 7; } dist;
feature ss01 { pos beh.init <0 0 77 0>; pos lam.medi <5 6 0 0>; pos beh.init beh.medi -9; } ss01;
"""
def curs(flags):
    return """
lookup CURS { lookupflag %s;
 pos cursive beh.init <anchor NULL> <anchor 0 100>;
 pos cursive beh.medi <anchor 480 -50> <anchor 0 100>;
 pos cursive beh.fina <anchor 520 30> <anchor NULL>;
 pos cursive lam.init <anchor NULL> <anchor 0 -30>;
 pos cursive lam.medi <anchor 330 10> <anchor 0 -30>;
 pos cursive lam.fina <anchor 470 -20> <anchor NULL>;
 pos cursive meem.init <anchor NULL> <anchor 10 60>;
 pos cursive meem.medi <anchor 400 0> <anchor 5 60>;
 pos cursive meem.fina <anchor 500 15> <anchor NULL>;
 pos cursive alef.fina <anchor 300 25> <anchor NULL>;
 pos cursive tatweel <anchor 200 0> <anchor 0 0>;
 pos cursive seen.tail <anchor 330 40> <anchor 0 -10>;
} CURS;
feature curs { lookup CURS; } curs;
""" % flags
MARKCLASSES = """
markClass fatha <anchor 100 700> @TOP;
markClass damma <anchor 90 710 contourpoint 3> @TOP;
markClass kasra <anchor 110 -100 <device 11 1, 12 2> <device NULL>> @BOT;
markClass shadda <anchor 120 720> @TOP2;
markClass sukun <anchor 50 690> @TOP2;
"""
FEA_MARK = MARKCLASSES + """
lookup MB1 { pos base beh.init <anchor 300 800> mark @TOP; pos base beh.init <anchor 280 -60> mark @BOT; pos base beh.medi <anchor 250 805> mark @TOP;
 pos base beh.fina <anchor 330 790> mark @TOP; pos base beh.fina <anchor 300 -70> mark @BOT;
 pos base lam.init <anchor 190 900> mark @TOP; pos base lam.medi <anchor 180 900> mark @TOP; pos base lam.fina <anchor 250 900> mark @TOP;
 pos base meem.init <anchor 240 700> mark @TOP; pos base meem.medi <anchor 215 700> mark @TOP; pos base meem.fina <anchor 270 700> mark @TOP;
 pos base alef.fina <anchor 160 1000> mark @TOP; pos base alef <anchor 150 1000> mark @TOP;
 pos base seen.head <anchor 200 650> mark @TOP; pos base seen.tail <anchor 160 640> mark @TOP;
 pos base beh <anchor 300 800> mark @TOP; pos base tatweel <anchor 100 600> mark @TOP;
} MB1;
lookup MB2 { pos base beh.init <anchor 300 800> mark @TOP2; pos base lam.init <anchor 190 900> mark @TOP2; pos base meem.fina <anchor 270 700> mark @TOP2; pos base alef.fina <anchor 160 1000> mark @TOP2; } MB2;
lookup ML { pos ligature lam_alef <anchor 200 900> mark @TOP <anchor NULL> mark @BOT ligComponent <anchor 520 950> mark @TOP <anchor 500 -80> mark @BOT;
 pos ligature lam_alef.fina <anchor 210 900> mark @TOP ligComponent <anchor 530 950> mark @TOP;
 pos ligature lam_alef <anchor 205 905> mark @TOP2 ligComponent <anchor 525 955> mark @TOP2; } ML;
lookup MM { lookupflag UseMarkFilteringSet [fatha damma shadda sukun];
 markClass shadda <anchor 60 150> @MMTOP;
 pos mark fatha <anchor 100 200> mark @TOP2;
 pos mark damma <anchor 90 190> mark @TOP2;
} MM;
feature mark { lookup MB1; lookup MB2; lookup ML; } mark;
feature mkmk { lookup MM; } mkmk;
"""
FEA_CTX = MARKCLASSES + """
lookup K1 { pos beh.init <0 0 -25 0>; pos lam.init 15; } K1;
lookup K2 { pos beh.medi beh.fina -90; pos meem.medi lam.fina -70; } K2;
lookup K3 { pos meem.fina <0 33 0 0>; pos alef.fina <12 0 0 0>; } K3;
lookup K4 { pos base beh.init <anchor 300 850> mark @TOP; } K4;
feature kern {
 lookup CTX1 { pos beh.init' lookup K1 beh.medi' lookup K2 beh.fina; } CTX1;
 lookup CTX2 { pos meem.init beh.medi' lookup K3 lam.fina; pos lam.init lam.medi' lookup K1 meem.fina; } CTX2;
 lookup CTX3 { lookupflag IgnoreMarks; pos lam.init alef.fina' lookup K3; pos beh.init' lookup K1 lam.medi' lookup K2 meem.medi meem.fina; } CTX3;
 lookup CTX4 { pos [beh.init beh.medi]' lookup K1 [lam.fina meem.fina]; } CTX4;
} kern;
feature mark { lookup K4; pos base beh.medi <anchor 250 805> mark @TOP; } mark;
"""
FEA_MARK2 = FEA_MARK.replace("feature mkmk { lookup MM; } mkmk;","""@MA1=[fatha damma];
lookup MM2 { lookupflag MarkAttachmentType @MA1; pos mark damma <anchor 70 -300> mark @TOP; pos mark fatha <anchor 30 -310> mark @TOP; } MM2;
feature mkmk { lookup MM; lookup MM2; } mkmk;""")
FEA_ORDER = """
markClass fatha <anchor 11 12> @C1;
markClass damma <anchor 21 22> @C2;
markClass kasra <anchor 51 52> @C5;
markClass sukun <anchor 41 42> @C4;
markClass shadda <anchor 31 32> @C3;
lookup KD { pos mark damma <anchor 1000 2000> mark @C5; pos mark damma <anchor 1100 1900> mark @C4; } KD;
lookup SK { pos mark kasra <anchor 800 900> mark @C4; pos mark sukun <anchor 700 800> mark @C3; } SK;
lookup DF { pos mark fatha <anchor 500 600> mark @C2; pos mark fatha <anchor 400 450> mark @C5; } DF;
lookup B { pos base beh.init <anchor 100 200> mark @C1; pos base beh.init <anchor 120 210> mark @C2; pos base beh.init <anchor 140 220> mark @C5;
 pos base beh.medi <anchor 90 180> mark @C1; pos base beh.fina <anchor 95 185> mark @C2; pos base beh.fina <anchor 95 185> mark @C4;
 pos base lam.init <anchor 60 300> mark @C1; pos base lam.fina <anchor 65 310> mark @C5; pos base meem.medi <anchor 70 320> mark @C3; pos base alef.fina <anchor 10 20> mark @C1; } B;
lookup YB { pos beh.init <0 40 0 0>; pos beh.medi <5 -30 3 0>; pos lam.init <0 25 0 0>; pos meem.medi <-4 0 0 0>; pos fatha <0 7 0 0>; } YB;
lookup CUR { lookupflag RightToLeft IgnoreMarks;
 pos cursive beh.init <anchor NULL> <anchor 0 100>; pos cursive beh.medi <anchor 480 -50> <anchor 0 100>; pos cursive beh.fina <anchor 520 30> <anchor NULL>;
 pos cursive lam.init <anchor NULL> <anchor 0 -30>; pos cursive lam.medi <anchor 330 10> <anchor 0 -30>; pos cursive lam.fina <anchor 470 -20> <anchor NULL>;
 pos cursive meem.medi <anchor 400 0> <anchor 5 60>; pos cursive meem.fina <anchor 500 15> <anchor NULL>; pos cursive alef.fina <anchor 300 25> <anchor NULL>;
 pos cursive tatweel <anchor 200 0> <anchor 0 20>; } CUR;
feature mkmk { lookup KD; lookup SK; lookup DF; } mkmk;
feature mark { lookup B; } mark;
feature kern { lookup YB; } kern;
feature curs { lookup CUR; } curs;
"""
def fea_ltr(flags):
    return MARKCLASSES + """
lookup K { pos A V -80; pos V A <0 0 -60 0>; pos beh lam -25; pos A tatweel 12; pos [lam tatweel] <3 4 5 0> [A V] <1 0 2 0>; } K;
lookup CURS { lookupflag %s;
 pos cursive A <anchor 0 40> <anchor 600 -20>; pos cursive V <anchor 10 30> <anchor 610 25>; pos cursive beh <anchor 0 0> <anchor 600 100>;
 pos cursive lam <anchor 20 -30> <anchor 420 60>; pos cursive tatweel <anchor 0 10> <anchor 200 -10>; } CURS;
lookup MB { pos base A <anchor 300 800> mark @TOP; pos base A <anchor 280 -60> mark @BOT; pos base V <anchor 310 790> mark @TOP; pos base beh <anchor 250 805> mark @TOP;
 pos base lam <anchor 190 900> mark @TOP; pos base lam <anchor 180 -70> mark @BOT; pos base tatweel <anchor 100 600> mark @TOP; pos base A <anchor 300 850> mark @TOP2; pos base beh <anchor 260 840> mark @TOP2; } MB;
lookup MM { pos mark fatha <anchor 100 200> mark @TOP2; pos mark damma <anchor 90 190> mark @TOP2; } MM;
feature kern { lookup K; } kern;
feature curs { lookup CURS; } curs;
feature mark { lookup MB; } mark;
feature mkmk { lookup MM; } mkmk;
""" % flags
def make():
    fonts=[]
    fonts.append(("kern",build(FEA_KERN),True))
    fonts.append(("curs-rtl",build(curs("RightToLeft IgnoreMarks")+FEA_MARK),True))
    fonts.append(("curs-ltr",build(curs("IgnoreMarks")+FEA_MARK),True))
    fonts.append(("curs-plain",build(curs("0")),True))
    fonts.append(("marks",build(FEA_MARK2),True))
    fonts.append(("context",build(FEA_CTX),True))
    fonts.append(("order",build(FEA_ORDER),True))
    fonts.append(("ltr-curs",build(fea_ltr("IgnoreMarks")),True))
    fonts.append(("ltr-curs-flag",build(fea_ltr("RightToLeft IgnoreMarks")),True))
    fonts.append(("nogdef",build(curs("RightToLeft")+FEA_MARK,with_gdef=False),False))
    return fonts

LETTERS=[0x628,0x627,0x644,0x645,0x633,0x640]
MARKCP=[0x64E,0x64F,0x650,0x651,0x652]
OTHER=[0x20,0x200C,0x200D,0x41,0x56]
OFFS=[None,"kern","mark","mkmk","curs"]
def texts(rnd,n):
    out=[]
    # chosen words
    fixed=[[0x628],[0x628,0x628],[0x628,0x628,0x628],[0x628,0x64E,0x628,0x651,0x628],[0x644,0x627],[0x644,0x64E,0x627],[0x644,0x64E,0x651,0x627],
           [0x644,0x644,0x627],[0x633,0x64E],[0x633,0x628,0x64E,0x651,0x64F],[0x628,0x200D,0x628],[0x628,0x200C,0x628],[0x628,0x640,0x645],
           [0x64E],[0x651,0x64E],[0x41,0x56],[0x56,0x41],[0x628,0x20,0x628],[0x645,0x645,0x645,0x644,0x627],[0x628,0x628,0x64E,0x64F,0x650,0x651,0x652],
           [0x628,0x644,0x64F,0x627],[0x644,0x650,0x627,0x64E],[0x644,0x651,0x627],[0x645,0x644,0x64E,0x64F,0x627,0x651],[0x644,0x64E,0x200D,0x627],
           [0x633,0x64E,0x64F],[0x628,0x633,0x651,0x64E],[0x633,0x633,0x64E],[0x628,0x628,0x628,0x64E],[0x645,0x628,0x64E,0x645,0x64F,0x628,0x650,0x645]]
    out+=fixed
    while len(out)<n:
        ln=rnd.randint(1,9)
        t=[]
        for _ in range(ln):
            r=rnd.random()
            if r<0.62: t.append(rnd.choice(LETTERS))
            elif r<0.88: t.append(rnd.choice(MARKCP))
            else: t.append(rnd.choice(OTHER))
        out.append(t)
    return out
def ltr_texts(rnd,n):
    """Latin letters and Arabic letters with no forms, marks in the order the reference shaper normalizes to (shadda first, then fatha, damma, kasra, sukun)."""
    out=[[0x41,0x56],[0x56,0x41],[0x41,0x41,0x41],[0x41,0x56,0x41,0x56],[0x41,0x64E],[0x41,0x64E,0x64F],[0x41,0x651,0x64E],[0x628,0x644,0x640,0x41],[0x644,0x64E,0x640,0x628,0x652]]
    marks=[0x64E,0x64F,0x650,0x651,0x652]
    while len(out)<n:
        t=[]
        for _ in range(rnd.randint(1,8)):
            t.append(rnd.choice([0x41,0x56,0x41,0x56,0x628,0x644,0x640,0x20]))
            if rnd.random()<0.4:
                t+=sorted(rnd.sample(marks,rnd.randint(1,3)),key=lambda c:{0x651:28,0x64E:30,0x64F:31,0x650:32,0x652:34}[c])
        out.append(t)
    return out
def shape(fontbytes,cps,off,direction="rtl",on=None,script="Arab"):
    face=hb.Face(fontbytes); font=hb.Font(face)
    buf=hb.Buffer(); buf.add_str("".join(chr(c) for c in cps)); buf.direction=direction; buf.script=script
    buf.cluster_level=hb.BufferClusterLevel.MONOTONE_GRAPHEMES
    feats={off:False} if off else {}
    if on: feats[on]=True
    hb.shape(font,buf,feats)
    # the glyphs in logical order: a right-to-left run comes out reversed
    gi=buf.glyph_infos[::-1] if direction=="rtl" else buf.glyph_infos
    gp=buf.glyph_positions[::-1] if direction=="rtl" else buf.glyph_positions
    return ([i.codepoint for i in gi],[i.cluster for i in gi],[p.x_advance for p in gp],[p.y_advance for p in gp],[p.x_offset for p in gp],[p.y_offset for p in gp])
def main(outdir):
    rnd=random.Random(1219)
    fonts=make()
    with open(outdir+"/gpos_fonts.txt","w",newline="\n") as f:
        f.write("# made fonts of the GPOS tests: name, whether it has GDEF, the font as base64\n")
        for n,d,g in fonts:
            f.write("%s\t%d\t%s\n"%(n,1 if g else 0,base64.b64encode(d).decode()))
    ver=hb.version_string()
    n=0
    with open(outdir+"/gpos_cases.txt","w",newline="\n") as f:
        f.write("# reference shaper %s, binding %s: font number, code points, feature switched off (- for none), then per glyph in logical order: gid cluster x_advance y_advance x_offset y_offset (six lists), then the direction (rtl or ltr) and a feature switched on (- for none)\n"%(ver,hb.__version__))
        for k,(name,d,g) in enumerate(fonts):
            if name.startswith("ltr"):
                # Latin script, left to right, the glyphs as the font's cmap gives them (no joining forms)
                for ti,t in enumerate(ltr_texts(rnd,50)):
                    for off in OFFS:
                        if off and ti>=20 and ti%3!=0: continue
                        r=shape(d,t,off,"ltr",None,"Latn")
                        f.write("\t".join([str(k)," ".join(map(str,t)),off or "-"]+[" ".join(map(str,x)) for x in r]+["ltr","-"])+"\n")
                        n+=1
                continue
            ts=texts(rnd,70)
            for ti,t in enumerate(ts):
                runs=[]
                for off in OFFS:
                    if off and ti>=30 and ti%3!=0: continue
                    runs.append((off,"rtl",None))
                # a feature of the font switched on (the first font has `ss01` in GSUB and GPOS)
                if k==0 and ti%3==0: runs.append((None,"rtl","ss01"))
                for off,direction,on in runs:
                    r=shape(d,t,off,direction,on)
                    f.write("\t".join([str(k)," ".join(map(str,t)),off or "-"]+[" ".join(map(str,x)) for x in r]+[direction,on or "-"])+"\n")
                    n+=1
    print(n,"records")

if __name__ == "__main__":
    main(sys.argv[1])
