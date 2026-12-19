import struct,sys
def u16(d,i): return struct.unpack('>H',d[i:i+2])[0]
def s16(d,i): return struct.unpack('>h',d[i:i+2])[0]
def u32(d,i): return struct.unpack('>I',d[i:i+4])[0]
def tables(d):
    n=u16(d,4); return {d[12+16*i:16+16*i].decode('latin1'):(u32(d,20+16*i),u32(d,24+16*i)) for i in range(n)}
def cmap(d,t):
    o,l=t['cmap']; n=u16(d,o+2); m={}
    for i in range(n):
        p,e,so=u16(d,o+4+8*i),u16(d,o+6+8*i),u32(d,o+8+8*i)
        s=o+so; f=u16(d,s)
        if f==4:
            sc=u16(d,s+6)//2
            ends=[u16(d,s+14+2*k) for k in range(sc)]
            st=s+16+2*sc
            starts=[u16(d,st+2*k) for k in range(sc)]
            dl=[u16(d,st+2*sc+2*k) for k in range(sc)]
            ro=[u16(d,st+4*sc+2*k) for k in range(sc)]
            for k in range(sc):
                for c in range(starts[k],ends[k]+1):
                    if c==0xFFFF: continue
                    if ro[k]==0: g=(c+dl[k])&0xFFFF
                    else:
                        g=u16(d,st+4*sc+2*k+ro[k]+2*(c-starts[k]))
                        if g: g=(g+dl[k])&0xFFFF
                    if g: m[c]=g
    return m
def cov(d,o):
    f=u16(d,o); n=u16(d,o+2); r={}
    if f==1:
        for i in range(n): r[u16(d,o+4+2*i)]=i
    else:
        for i in range(n):
            s,e,c=u16(d,o+4+6*i),u16(d,o+6+6*i),u16(d,o+8+6*i)
            for g in range(s,e+1): r[g]=c+g-s
    return r
def cls(d,o):
    f=u16(d,o); r={}
    if f==1:
        s=u16(d,o+2);n=u16(d,o+4)
        for i in range(n): r[s+i]=u16(d,o+6+2*i)
    else:
        n=u16(d,o+2)
        for i in range(n):
            s,e,c=u16(d,o+4+6*i),u16(d,o+6+6*i),u16(d,o+8+6*i)
            for g in range(s,e+1): r[g]=c
    return r
def vsize(f): return 2*bin(f&255).count('1')
def kern_subs(d,t):
    o,l=t['GPOS']
    sl=o+u16(d,o+4); fl=o+u16(d,o+6); ll=o+u16(d,o+8)
    scripts={d[sl+2+6*i:sl+6+6*i]:sl+u16(d,sl+2+6*i+4) for i in range(u16(d,sl))}
    sc=scripts.get(b'latn') or scripts.get(b'DFLT')
    if not sc: return []
    dl=u16(d,sc); lang=sc+dl
    feats=[u16(d,lang+6+2*i) for i in range(u16(d,lang+4))]
    req=u16(d,lang+2)
    if req!=0xFFFF: feats=[req]+feats
    lks=set()
    for fi in feats:
        if d[fl+2+6*fi:fl+6+6*fi]==b'kern':
            ft=fl+u16(d,fl+2+6*fi+4)
            for q in range(u16(d,ft+2)): lks.add(u16(d,ft+4+2*q))
    out=[]
    for li in sorted(lks):
        lo=ll+u16(d,ll+2+2*li); lt=u16(d,lo)
        for q in range(u16(d,lo+4)):
            sub=lo+u16(d,lo+6+2*q)
            if lt==9: sub=sub+u32(d,sub+4)
            if lt in (2,9): out.append((li,sub))
    return out
def kern(d,subs,l,r):
    total=0;done=None
    for li,s in subs:
        if li==done: continue
        f=u16(d,s); c=cov(d,s+u16(d,s+2)); f1=u16(d,s+4); f2=u16(d,s+6)
        if l not in c: continue
        s1,s2=vsize(f1),vsize(f2)
        at=2*((f1&1)+((f1>>1)&1)) if f1&4 else None
        v=None
        if f==1:
            ps=s+u16(d,s+10+2*c[l]); n=u16(d,ps); rec=2+s1+s2
            for i in range(n):
                if u16(d,ps+2+rec*i)==r:
                    v=s16(d,ps+2+rec*i+2+at) if at is not None else 0
        else:
            c1=cls(d,s+u16(d,s+8)).get(l,0); c2=cls(d,s+u16(d,s+10)).get(r,0)
            n1,n2=u16(d,s+12),u16(d,s+14)
            if c1<n1 and c2<n2:
                v=s16(d,s+16+(c1*n2+c2)*(s1+s2)+at) if at is not None else 0
        if v is not None: total+=v; done=li
    return total
def h(vals):
    x=7
    for v in vals:
        x=(x*131+(v&0xFFFFFFFF))%1000000007
    return x
if __name__=='__main__':
    for fn in sys.argv[1:]:
        d=open(fn,'rb').read(); t=tables(d)
        m=cmap(d,t)
        ho=t['head'][0]; nm=u16(d,t['maxp'][0]+4); nhm=u16(d,t['hhea'][0]+34)
        ho2,_=t['hmtx']
        def adv(g): return u16(d,ho2+4*(g if g<nhm else nhm-1))
        subs=kern_subs(d,t)
        print(fn.split('/')[-1],len(d),'upem',u16(d,ho+18),'glyphs',nm,'nhm',nhm,'subs',len(subs),'mapped',len(m))
        ascii_=[m.get(c,0) for c in range(32,127)]
        print(' ascii glyphs hash',h(ascii_),'adv hash',h([adv(g) for g in ascii_]))
        pairs=[kern(d,subs,a,b) for a in ascii_ for b in ascii_]
        print(' kern hash',h(pairs),'nonzero',sum(1 for p in pairs if p),'min',min(pairs))
        A,V,T,o_=m.get(65,0),m.get(86,0),m.get(84,0),m.get(111,0)
        print(' A',A,'V',V,'advA',adv(A),'kern AV',kern(d,subs,A,V),'TO',kern(d,subs,T,o_),'AT',kern(d,subs,A,T))
        print(' allcp hash',h([m.get(c,0) for c in range(65536)]),'adv-all hash',h([adv(g) for g in range(nm)]),'mapped',len(m))
