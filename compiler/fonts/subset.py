# Rebuilds the bundled font of `std.gfx` (`gfx.Font.default()`), once, by hand (needs `pip install fonttools`):
#   python -I compiler/fonts/subset.py NotoSans[wdth,wght].ttf
# The source is Noto Sans (SIL Open Font License 1.1, `OFL.txt`), taken from
# https://github.com/google/fonts/tree/main/ofl/notosans. The variable font is set to weight 400 and width 100, then
# cut down to Basic Latin, Latin-1, Latin Extended-A (Turkish, Central European), Greek, Cyrillic, common punctuation,
# arrows and a few symbols; hinting, `GSUB`, `GDEF` and the variation tables are dropped, `GPOS` keeps `kern`.
# The result is `NotoSans-Regular-subset.ttf`, and `compiler/std/gfx_font.sq` is the same bytes as Base64 text
# (the library inside the compiler is text, so the font travels as text); `compiler/tests/gfx.rs` checks they agree.
import base64, os, sys
from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

here = os.path.dirname(os.path.abspath(__file__))
f = TTFont(sys.argv[1], recalcTimestamp=False)
inst = instancer.instantiateVariableFont(f, {'wght': 400, 'wdth': 100}, inplace=False)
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
ttf = os.path.join(here, 'NotoSans-Regular-subset.ttf')
inst.save(ttf)
data = open(ttf, 'rb').read()
b64 = base64.b64encode(data).decode()
with open(os.path.join(here, '..', 'std', 'gfx_font.sq'), 'w', newline='\n') as out:
    out.write('// The font of `gfx.Font.default()`: Noto Sans Regular (SIL Open Font License 1.1, `compiler/fonts/OFL.txt`), cut down to Latin,\n')
    out.write('// Greek, Cyrillic and common symbols (`compiler/fonts/subset.py`), %d bytes, as Base64. Generated; do not edit.\n' % len(data))
    out.write('fn base64()->Str{\n"%s"\n}\n' % b64)
    # The decoder is here and not `base64.decode_bytes`: a loop over the bytes of the text is several times faster, and the font
    # is decoded in every game's first frame.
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
fn bytes()->Bytes{
let s=gfx_font.base64()
let n=s.byte_len()
var out:Buf[U8]=Buf.new(n/4*3)
var i=0
var o=0
while i+3<n{
let v=gfx_font.sextet(s.byte_at(i))*262144+gfx_font.sextet(s.byte_at(i+1))*4096+gfx_font.sextet(s.byte_at(i+2))*64+gfx_font.sextet(s.byte_at(i+3))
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
impl gfx.Font{
/// The bundled font (Noto Sans Regular: Latin, Greek, Cyrillic, common symbols; SIL Open Font License 1.1, `compiler/fonts/OFL.txt`).
pub fn default()->gfx.Font{
match gfx.Font.parse(gfx_font.bytes()){
ok(f)=>f
err(e)=>panic("the bundled font is broken: {e}")
}
}
}
''')
print(len(data), len(b64))
