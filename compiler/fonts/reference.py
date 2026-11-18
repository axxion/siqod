# Writes the reference tables the font tests of `compiler/tests/gfx` compare `std.gfx`'s own reader with (`pip install fonttools`):
#   python -I compiler/fonts/reference.py
# `font_metrics.txt`: "CODE ADVANCE" for every character of the bundled font (`cmap` and `hmtx` as fontTools reads them), and
# `font_kerns.txt`: "LEFT RIGHT VALUE" for every pair of 45 letters and marks the font kerns (the first `GPOS` PairPos subtable of
# the `kern` feature that has the pair, in lookup order, as fontTools reads the tables). The reader in Siqod must give the same numbers.
import os
from fontTools.ttLib import TTFont

here = os.path.dirname(os.path.abspath(__file__))
tests = os.path.join(here, '..', 'tests', 'gfx')
f = TTFont(os.path.join(here, 'NotoSans-Regular-subset.ttf'))
cmap = f.getBestCmap()
hmtx = f['hmtx']
with open(os.path.join(tests, 'font_metrics.txt'), 'w', newline='\n') as out:
    for code in sorted(cmap):
        out.write('%d %d\n' % (code, hmtx[cmap[code]][0]))

gpos = f['GPOS'].table
feature_lookups = sorted({i for fr in gpos.FeatureList.FeatureRecord if fr.FeatureTag == 'kern' for i in fr.Feature.LookupListIndex})


def kern(a, b):
    for li in feature_lookups:
        for st in gpos.LookupList.Lookup[li].SubTable:
            if hasattr(st, 'ExtSubTable'):
                st = st.ExtSubTable
            if st.LookupType != 2 or a not in st.Coverage.glyphs:
                continue
            if st.Format == 1:
                ps = st.PairSet[st.Coverage.glyphs.index(a)]
                for rec in ps.PairValueRecord:
                    if rec.SecondGlyph == b:
                        return getattr(rec.Value1, 'XAdvance', 0) if rec.Value1 else 0
            else:
                c1 = st.ClassDef1.classDefs.get(a, 0)
                c2 = st.ClassDef2.classDefs.get(b, 0)
                rec = st.Class1Record[c1].Class2Record[c2]
                return getattr(rec.Value1, 'XAdvance', 0) if rec.Value1 else 0
    return 0


chars = list('AVWTYPLFRKJ7') + list('avwtyfrkxzoecdgqs') + list('.,:;-\'"') + list('ÀÁÉÖÜÇ') + ['Г', 'Т', 'Λ']
chars = chars[:48]
n = 0
with open(os.path.join(tests, 'font_kerns.txt'), 'w', newline='\n') as out:
    for x in chars:
        for y in chars:
            v = kern(cmap[ord(x)], cmap[ord(y)])
            out.write('%d %d %d\n' % (ord(x), ord(y), v))
            n += v != 0
print(len(cmap), len(chars) ** 2, n)
