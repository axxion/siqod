# Rebuilds the font of `std.ui` (`std.ui_font`), once, by hand (needs fontTools: `pip install fonttools`, 4.69.1 was used):
#   python -I compiler/fonts/subset_ui.py Inter-Variable.ttf NotoSansHebrew-Variable.ttf
# The source is Inter 4 (SIL Open Font License 1.1, `Inter-OFL.txt`; the licence header names no Reserved Font Name), https://github.com/rsms/inter. The subsets are modified versions and are
# named `OsSans` in their `name` table (see `rename` below and the reading in docs/design.md): the name table is not drawn, so no pixel and no metric depends on it; the copyright line (ID 0) and the licence strings (IDs 13, 14) stay.
# Two static instances are cut from the variable font, at opsz 14 (the text cut) and wght 400 (Regular) and 600 (SemiBold), then
#   * the tabular digits (`tnum` of `zero` to `nine` only: the punctuation that `tnum` also changes would space prose badly) and
#   * the disambiguation set `ss02` without its slashed zero (a capital I with serifs and an l with a tail: `cv08` is the I alone) are baked in:
# the outlines and the advance widths of the substituted glyphs are copied into the glyphs the characters map to, so the engine, which has no `GSUB`, draws them.
# The result is cut to the same range as the bundled Noto Sans (Basic Latin, Latin-1, Latin Extended-A, Greek, Cyrillic, common punctuation and symbols),
# hinting, `GSUB`, `GDEF` and the variation tables are dropped and `GPOS` keeps `kern`. `Inter-Regular-subset.ttf` and `Inter-SemiBold-subset.ttf` are written here and
# `compiler/std/ui_font.sq` holds the same bytes as Base64 text (the library inside the compiler is text); `compiler/tests/ui.rs` checks they agree.
# The third face is Noto Sans Hebrew (OFL, `NotoSansHebrew-OFL.txt`, no Reserved Font Name) at wght 400, cut to the letters, the final forms, the maqaf, the geresh and the gershayim
# (no points: marks need `GPOS`, which the engine does not have), so that a Hebrew label draws; Arabic and the other right-to-left scripts have no face here.
import base64, copy, os, sys
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.varLib import instancer

here = os.path.dirname(os.path.abspath(__file__))
SRC = sys.argv[1]
HEB = sys.argv[2]


def single_subst(font, tag):
    """The glyph substitutions of the single-substitution lookups of feature `tag`."""
    gsub = font['GSUB'].table
    out = {}
    for fr in gsub.FeatureList.FeatureRecord:
        if fr.FeatureTag != tag:
            continue
        for li in fr.Feature.LookupListIndex:
            lk = gsub.LookupList.Lookup[li]
            for st in lk.SubTable:
                st = st.ExtSubTable if lk.LookupType == 7 else st
                assert lk.LookupType in (1, 7) and type(st).__name__ == 'SingleSubst', (tag, lk.LookupType)
                out.update(st.mapping)
    return out


def rename(font, style):
    """The name records of a baked Inter face: `OsSans` instead of the name of the source (a modified version does not carry the name of the original, whatever the licence's Reserved Font Name clause says);
    the family, full and PostScript names and the unique ID are replaced, the copyright (0) and the licence (13, 14) are kept."""
    names = font['name']
    full = 'OsSans' if style == 'Regular' else 'OsSans ' + style
    for nid, text in ((1, full), (2, 'Regular'), (3, '4.001;OsSans-' + style), (4, 'OsSans ' + style), (6, 'OsSans-' + style)):
        names.setName(text, nid, 3, 1, 0x409)


def bake(weight):
    f = TTFont(SRC, recalcTimestamp=False)
    tnum = single_subst(f, 'tnum')
    ss02 = single_subst(f, 'ss02')
    inst = instancer.instantiateVariableFont(f, {'wght': weight, 'opsz': 14}, inplace=False)
    digits = ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine']
    swaps = {k: v for k, v in tnum.items() if k in digits}
    # ss02 also gives the slashed zero, which is not wanted: the zero stays plain (the digits are tabular and the I and l are told apart)
    swaps.update({k: v for k, v in ss02.items() if 'zero' not in k and k not in digits})
    glyf, hmtx = inst['glyf'], inst['hmtx']
    # the substituted outlines are taken from the unmodified glyphs with their components resolved (a tabular digit is a composite of the proportional one),
    # then written into the glyphs the characters map to; a composite that uses them (Idieresis) follows by itself
    gs = inst.getGlyphSet()
    flat = {}
    for tgt in set(swaps.values()):
        rec = DecomposingRecordingPen(gs)
        gs[tgt].draw(rec)
        pen = TTGlyphPen(None)
        rec.replay(pen)
        flat[tgt] = (pen.glyph(), hmtx[tgt][0])
    for src, tgt in swaps.items():
        g, adv = flat[tgt]
        g = copy.deepcopy(g)
        glyf[src] = g
        g.recalcBounds(glyf)
        hmtx[src] = (adv, g.xMin if g.numberOfContours else 0)
    u = list(range(0x20, 0x7f)) + list(range(0xa0, 0x180)) + [0x192, 0x2c6, 0x2c7, 0x2d8, 0x2d9, 0x2db, 0x2dc, 0x2dd]
    u += list(range(0x386, 0x3d0))
    u = [c for c in u if c not in (0x387, 0x38b, 0x38d, 0x3a2)]
    u += list(range(0x400, 0x460)) + [0x490, 0x491]
    u += [0x2013, 0x2014, 0x2018, 0x2019, 0x201a, 0x201c, 0x201d, 0x201e, 0x2020, 0x2021, 0x2022, 0x2026, 0x2030, 0x2039, 0x203a, 0x20ac, 0x20ba, 0x2122, 0x2190, 0x2191, 0x2192, 0x2193, 0x2212, 0x221e, 0x2260, 0x2264, 0x2265, 0x25a0, 0x25cf, 0x2713, 0xfffd]
    opt = subset.Options()
    opt.layout_features = ['kern']
    opt.hinting = False
    opt.notdef_outline = True
    opt.name_IDs = [0, 1, 2, 3, 4, 6, 13, 14]
    opt.drop_tables += ['DSIG', 'GDEF', 'GSUB', 'STAT', 'fvar', 'avar', 'gvar', 'HVAR', 'MVAR', 'FFTM', 'meta', 'cvt ', 'fpgm', 'prep', 'gasp']
    opt.glyph_names = False
    s = subset.Subsetter(opt)
    s.populate(unicodes=u)
    s.subset(inst)
    rename(inst, 'Regular' if weight == 400 else 'SemiBold')
    name = 'Inter-%s-subset.ttf' % ('Regular' if weight == 400 else 'SemiBold')
    path = os.path.join(here, name)
    inst.save(path)
    return name, open(path, 'rb').read()


def bake_hebrew():
    f = TTFont(HEB, recalcTimestamp=False)
    inst = instancer.instantiateVariableFont(f, {'wght': 400, 'wdth': 100}, inplace=False)
    u = list(range(0x5d0, 0x5eb)) + [0x5be, 0x5f0, 0x5f1, 0x5f2, 0x5f3, 0x5f4]
    opt = subset.Options()
    opt.layout_features = ['kern']
    opt.hinting = False
    opt.notdef_outline = True
    opt.name_IDs = [0, 1, 2, 3, 4, 6, 13, 14]
    opt.drop_tables += ['DSIG', 'GDEF', 'GSUB', 'STAT', 'fvar', 'avar', 'gvar', 'HVAR', 'MVAR', 'FFTM', 'meta', 'cvt ', 'fpgm', 'prep', 'gasp']
    opt.glyph_names = False
    s = subset.Subsetter(opt)
    s.populate(unicodes=u)
    s.subset(inst)
    name = 'NotoSansHebrew-Regular-subset.ttf'
    path = os.path.join(here, name)
    inst.save(path)
    return name, open(path, 'rb').read()


fonts = [bake(400), bake(600), bake_hebrew()]
with open(os.path.join(here, '..', 'std', 'ui_font.sq'), 'w', newline='\n') as out:
    out.write('// The font of `std.ui`: Inter Regular and SemiBold (SIL Open Font License 1.1, `compiler/fonts/Inter-OFL.txt`), cut down to Latin, Greek, Cyrillic and common symbols\n')
    out.write('// with tabular digits and a serifed I and tailed l baked in (`compiler/fonts/subset_ui.py`), %d and %d bytes, and Noto Sans Hebrew Regular (`compiler/fonts/NotoSansHebrew-OFL.txt`), %d bytes, as Base64. Generated; do not edit.\n' % (len(fonts[0][1]), len(fonts[1][1]), len(fonts[2][1])))
    for (name, data), fn in zip(fonts, ['regular64', 'semibold64', 'hebrew64']):
        out.write('fn %s()->Str{\n"%s"\n}\n' % (fn, base64.b64encode(data).decode()))
    out.write('''// The value of a Base64 letter.
fn sextet(c:Int)->Int{
if c>=65 and c<=90{
c-65
}else if c>=97 and c<=122{
c-71
}else if c>=48 and c<=57{
c+4
}else if c==43{
62
}else{
63
}
}
fn decode(s:Str)->Bytes{
let n=s.byte_len()
var out:Buf[U8]=Buf.new(n/4*3)
var i=0
var o=0
while i+3<n{
let v=ui_font.sextet(s.byte_at(i))*262144+ui_font.sextet(s.byte_at(i+1))*4096+ui_font.sextet(s.byte_at(i+2))*64+ui_font.sextet(s.byte_at(i+3))
out[o]=(v>>16).to[U8]()
out[o+1]=((v>>8)&255).to[U8]()
out[o+2]=(v&255).to[U8]()
o+=3
i+=4
}
var cut=0
if s.byte_at(n-1)==61{
cut+=1
}
if s.byte_at(n-2)==61{
cut+=1
}
out.to_bytes()[0..o-cut]
}
fn parse(s:Str)->gfx.Font{
match gfx.Font.parse(ui_font.decode(s)){
ok(f)=>f
err(e)=>panic("the interface font is broken: {e}")
}
}
/// Inter Regular (400): the font of `std.ui`, with tabular digits and a serifed I.
pub fn regular()->gfx.Font{
ui_font.parse(ui_font.regular64())
}
/// Inter SemiBold (600), for the titles and the labels that need weight.
pub fn semibold()->gfx.Font{
ui_font.parse(ui_font.semibold64())
}
/// Noto Sans Hebrew Regular (the letters only: no points, which need mark positioning), the face of the Hebrew runs of a text.
pub fn hebrew()->gfx.Font{
ui_font.parse(ui_font.hebrew64())
}
/// Whether the code point is a Hebrew letter or sign (the block U+0590 to U+05FF and the presentation forms U+FB1D to U+FB4F): the faces above have no glyph for it but `hebrew()`.
pub fn is_hebrew(code:Int)->Bool{
(code>=1424 and code<=1535) or (code>=64285 and code<=64335)
}
/// Whether `s` has a Hebrew letter.
pub fn has_hebrew(s:Str)->Bool{
for c in s.chars(){
if ui_font.is_hebrew(c.code()){
return true
}
}
false
}
/// The runs of `s` that need one face: each a piece of text and whether it is Hebrew (a space or a digit between two Hebrew letters belongs to the run of the letters before it only when
/// both neighbours are Hebrew, so that the faces change as little as possible). In logical order.
pub fn runs(s:Str)->List[(Str,Bool)]{
var out:List[(Str,Bool)]=[]
var cur=""
var he=false
var first=true
for c in s.chars(){
let h=ui_font.is_hebrew(c.code())
if first{
he=h
first=false
}
if h!=he{
out.push((cur,he))
cur=""
he=h
}
cur+="{c}"
}
if not first{
out.push((cur,he))
}
out
}
/// The width of `s` at `size` pixels with `base` for everything but the Hebrew letters, which come from `he`: the sum of the widths of the runs in logical order (the same number whatever the visual order).
pub fn measure(base:gfx.Font,he:gfx.Font,s:Str,size:Float)->Float{
if not ui_font.has_hebrew(s){
return base.measure(s,size)
}
var w=0.0
for r in ui_font.runs(s){
w+=if r.1{he.measure(r.0,size)}else{base.measure(r.0,size)}
}
w
}
''')
for name, data in fonts:
    print(name, len(data))
