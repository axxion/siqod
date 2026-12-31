#!/usr/bin/env python3
"""Mutation test of the optimizer check (docs/verification.md): each mutant is a copy of `selfhost/` with a few
characters of one rule changed, built with a seed compiler; the check must notice. A mutant is caught when
`siq selfcheck-opt part K` prints a `FAIL` line or ends with a trap for some part K (`opt_exh.rs` reports a trap as a
`FAIL part K ended ...` line), when the interval line shows a change of precision (also asserted there), or when the Python
oracle (`opt_oracle.py --quick`) fails; otherwise it survived, which is a gap in the check.

    python opt_mutants.py --seed PATH --work DIR [--jobs N] [--only m01,m02]
    python opt_mutants.py --check

PATH is a compiler that can build `selfhost/` (the pinned seed), DIR a scratch directory (deleted at the end).
Nothing in the repository is changed. `--check` builds nothing: it says which edits no longer match the sources. A new rule in
`opt.sq`, `ranges.sq`, `opt_sum.sq`, `codegen.sq` (`magic`) or `interp.sq`, and a new pass, should come with a mutant here. Standard library only.
"""
import concurrent.futures
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))

# The parts of `siq selfcheck-opt part K` (`optcheck.parts()`).
PARTS = 22

# (name, what, [(file, old, new)]): `old` must occur exactly once in the file (lines are joined with \n).
MUTANTS = [
    ("m01", "x <= x folded to false (x < x stays false)",
     [("opt.sq", "if op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge{\nreturn(Fold.FConst(sir.Const.KBool(true))",
       "if op==sir.SBin.Eq or op==sir.SBin.Ge{\nreturn(Fold.FConst(sir.Const.KBool(true))"),
      ("opt.sq", "if op==sir.SBin.Ne or op==sir.SBin.Lt or op==sir.SBin.Gt{\nreturn(Fold.FConst(sir.Const.KBool(false))",
       "if op==sir.SBin.Ne or op==sir.SBin.Lt or op==sir.SBin.Gt or op==sir.SBin.Le{\nreturn(Fold.FConst(sir.Const.KBool(false))")]),
    ("m02", "a shift by the width folded", [("opt.sq", "y<types.int_bits(t)and y<=31", "y<=types.int_bits(t)and y<=31")]),
    ("m03", "0 - x rewritten to x",
     [("opt.sq", "}else if op==sir.SBin.Sub or op==sir.SBin.Shl or op==sir.SBin.Shr{\nlet rn=",
       "}else if op==sir.SBin.Sub or op==sir.SBin.Shl or op==sir.SBin.Shr{\nif kx==some(0)and op==sir.SBin.Sub{\nreturn(Fold.FCopy(b),\"mutant\")\n}\nlet rn=")]),
    ("m04", "x % 2 folded to 0", [("opt.sq", "}else if op==sir.SBin.Rem{\nif ky==some(1){", "}else if op==sir.SBin.Rem{\nif ky==some(2){")]),
    ("m05", "1 / x rewritten to x",
     [("opt.sq", "}else if op==sir.SBin.Div{\nif ky==some(1){", "}else if op==sir.SBin.Div{\nif kx==some(1){\nreturn(Fold.FCopy(b),\"mutant\")\n}\nif ky==some(1){")]),
    ("m06", "x / x folded to 1 (the trap at 0 is dropped)",
     [("opt.sq", "if a==b{\nif op==sir.SBin.Sub or op==sir.SBin.Xor{", "if a==b{\nif op==sir.SBin.Div{\nreturn(Fold.FConst(sir.Const.KInt(1)),\"mutant\")\n}\nif op==sir.SBin.Sub or op==sir.SBin.Xor{")]),
    ("m07", "x % x folded to 0 (the trap at 0 is dropped)",
     [("opt.sq", "if a==b{\nif op==sir.SBin.Sub or op==sir.SBin.Xor{", "if a==b{\nif op==sir.SBin.Rem{\nreturn(Fold.FConst(sir.Const.KInt(0)),\"mutant\")\n}\nif op==sir.SBin.Sub or op==sir.SBin.Xor{")]),
    ("m08", "x < x folded to true",
     [("opt.sq", "if op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge{\nreturn(Fold.FConst(sir.Const.KBool(true))",
       "if op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge or op==sir.SBin.Lt{\nreturn(Fold.FConst(sir.Const.KBool(true))")]),
    ("m09", "negation folded one value past the range", [("opt.sq", "if-x>=r.0 and-x<=r.1{", "if-x>=r.0 and-x<=r.1+1{")]),
    ("m10", "unsigned ~x off by one", [("opt.sq", "(1<<types.int_bits(t))-1-x", "(1<<types.int_bits(t))-2-x")]),
    ("m11", "x == x folded to true on floats",
     [("opt.sq", "TChar=>return(Fold.FConst(sir.Const.KBool(op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge)),",
       "TFloat(_)=>return(Fold.FConst(sir.Const.KBool(op==sir.SBin.Eq)),\"mutant\")\nTChar=>return(Fold.FConst(sir.Const.KBool(op==sir.SBin.Eq or op==sir.SBin.Le or op==sir.SBin.Ge)),")]),
    ("m12", "x - x folded to 0 on floats",
     [("opt.sq", "// Booleans and characters compared with themselves.\nif a==b and is_cmp(op){",
       "// Booleans and characters compared with themselves.\nif a==b and op==sir.SBin.Sub{\nreturn(Fold.FConst(sir.Const.KInt(0)),\"mutant\")\n}\nif a==b and is_cmp(op){")]),
    ("m13", "a fold result one past the type's range accepted", [("opt.sq", "if v>=r.0 and v<=r.1{\nreturn(Fold.FConst(sir.Const.KInt(v))", "if v>=r.0 and v<=r.1+1{\nreturn(Fold.FConst(sir.Const.KInt(v))")]),
    ("m14", "is_pure: x / 0 droppable", [("opt.sq", "some(KInt(i))=>return i>0 and i<LIM", "some(KInt(i))=>return i>=0 and i<LIM")]),
    ("m15", "is_pure: a shift by the width droppable", [("opt.sq", "some(KInt(i))=>return i>=0 and i<types.int_bits(t)", "some(KInt(i))=>return i>=0 and i<=types.int_bits(t)")]),
    ("m16", "1 * x rewritten to the wrong operand", [("opt.sq", "if kx==some(1){\nreturn(Fold.FCopy(b)", "if kx==some(1){\nreturn(Fold.FCopy(a)")]),
    ("m17", "3-way compare says less for equal", [("opt.sq", "fn cmp3(x:Int,y:Int)->Int{\nif x<y{", "fn cmp3(x:Int,y:Int)->Int{\nif x<=y{")]),
    ("m18", "ranges.result, sum: upper test one too weak (the sum overflows)", [("ranges.sq", "not((b>0 and a>TOP-b)", "not((b>1 and a>TOP-b+1)")]),
    ("m19", "ranges.result, sum: gives up one value early (sound, less precise)", [("ranges.sq", "not((b>0 and a>TOP-b)", "not((b>0 and a>=TOP-b)")]),
    ("m20", "ranges.result, product: upper end one too small (unsound)", [("ranges.sq", "r=(lo,hi)\n}\nDiv", "r=(lo,hi-1)\n}\nDiv")]),
    ("m21", "ranges.result, product: a corner left out (unsound)", [("ranges.sq", "for c in[q.0,q.1]{", "for c in[q.0,q.0]{")]),
    ("m22", "magic: shift off by one", [("codegen.sq", "(ms,p-64)", "(ms,p-63)")]),
    ("m23", "magic: multiplier off by one", [("codegen.sq", "let m=q2+1\n", "let m=q2+2\n")]),
    ("m24", "interpreter: a shift by the width accepted", [("interp.sq", "if y>=0 and y<bits{\nreturn ok(y)", "if y>=0 and y<=bits{\nreturn ok(y)")]),
    ("m25", "interpreter: MIN % -1 is not 0",
     [("interp.sq", "return fit_mag(wide.mag_neg(wide.mag_of_int(x)),it)\n}\nreturn ok(Rv.RInt(0))", "return fit_mag(wide.mag_neg(wide.mag_of_int(x)),it)\n}\nreturn fit_mag(wide.mag_neg(wide.mag_of_int(x)),it)")]),
    ("m26", "the U32 product bug of 6.9 put back", [("wide.sq", "m.lo>=0 and m.lo<(1<<bits)", "m.lo<(1<<bits)")]),
    ("m27", "constant fold of % with the sign of the divisor", [("opt.sq", "res=some(x%y)", "res=some((x%y+y)%y)")]),
    ("m28", ">> folded by division (rounds a negative value toward zero)",
     [("opt.sq", "if x>=0 and y>=0 and y<types.int_bits(t){\nres=some(x>>y)", "if y>=0 and y<types.int_bits(t){\nres=some(x/(1<<y))")]),
    # SP.7 / 9.21 rule-family mutants (caught by opt_exh sweeps):
    ("m29", "rem_test: bitmask off by one (m0 - 2 instead of m0 - 1)",
     [("opt.sq", "sir.Inst.IConst(sir.Const.KInt(m0-1))", "sir.Inst.IConst(sir.Const.KInt(m0-2))")],
     "rem_test_exhaustive_8bit_and_sampled_16bit_64bit"),
    ("m30", "imul 3/5/9 -> lea: scale off by one",
     [("codegen.sq", "self.a.lea(w,x64.mem_indexed(xr,xr,self.imm[y]-1,0))", "self.a.lea(w,x64.mem_indexed(xr,xr,self.imm[y]-2,0))")],
     "imul_3_5_9_lea_exhaustive_8bit_and_boundaries"),
    ("m31", "thread_cond: threads edge to the wrong target",
     [("opt.sq", "let pick=if passes&TMUT!=0{not j.2}else{j.2}", "let pick=not j.2")],
     "thread_cond_exhaustive_and_mutant"),
    ("m32", "flat_pops: reads element from list after drop_at instead of before",
     [("opt.sq", "if e>=0 and uses[e]>0{\nf.values[e].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"index\",[xs,at]))\nkeep.push(e)\n}\nf.values[l].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"List.drop_at\",[xs,at]))\nkeep.push(l)",
       "f.values[l].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"List.drop_at\",[xs,at]))\nkeep.push(l)\nif e>=0 and uses[e]>0{\nf.values[e].def=sir.ValueDef.DInst(sir.Inst.IBuiltin(\"index\",[l,at]))\nkeep.push(e)\n}")],
     "flat_pops_exhaustive_and_disable"),
    ("m33", "pair_fuse: uses longer source length instead of shorter",
     [("opt.sq", "let mm=if passes&PMUT_LEN!=0{", "let mm=if true{")],
     "pair_fuse_exhaustive_and_mutants"),
    ("m34", "vector_loops: skips scalar tail element",
     [("vecloop.sq", "if passes&VMUT_TAIL!=0{", "if true{")],
     "vector_loops_unit_stride_sweep_and_mutants"),
    # Caught by programs whose output is recorded (`BINARY::TEST`):
    ("m35", "sums: one sum given to two variables keeps the second one's number where the condition is false",
     [("opt_sum.sq", "if s>=0 and other.args[k]!=s{\nreturn false\n}\n", "")], "range_programs::native_code_prints_the_same"),
    ("m36", "sums: x - s taken for s - x", [("opt_sum.sq", "}else if other.args[k]==y and op==sir.SBin.Add{", "}else if other.args[k]==y{")],
     "range_programs::generated_programs_agree_with_the_interpreter"),
    ("m37", "sums: the opposite of `<` is `>`", [("opt_sum.sq", 'Lt=>if taken{"lt"}else{"ge"}', 'Lt=>if taken{"lt"}else{"gt"}')],
     "range_programs::generated_programs_agree_with_the_interpreter"),
    ("m38", "sums: a variable that gets another number in the arm is not looked at",
     [("opt_sum.sq", "if x!=other.args[k]and not sums.any(|m|m.0==x){", "if false and x!=other.args[k]and not sums.any(|m|m.0==x){")],
     "range_programs::generated_programs_agree_with_the_interpreter"),
    ("m39", "equal calls: a call with an effect is made once", [("opt.sq", "if pure[g]and flat_scalar(f.ty(v))and args.all(", "if flat_scalar(f.ty(v))and args.all(")],
     "same_calls::an_equal_operation_or_pure_call_is_made_once"),
    ("m40", "equal calls: the arguments are not compared", [("opt.sq", 'key="{key} {first_const(f,mut ints,find(rep,a))}"', 'key="{key} {first_const(f,mut ints,find(rep,a))*0}"')],
     "range_programs::native_code_prints_the_same"),
    # (The test of the types in `first_const` has no mutant: the other operand, or the parameter of the function, gives both constants one type.)
    ("m41", "rounding (AArch64 hosts): `floor` and `ceil` change places",
     [("codegen.sq", 'if name=="math.sys_ceil"{1}else if name=="math.sys_floor"{2}', 'if name=="math.sys_ceil"{2}else if name=="math.sys_floor"{1}')],
     "range_programs::native_code_prints_the_same"),
    ("m42", "rounding (AArch64 hosts): a program's own `floor` of `Float` is taken for the library's",
     [("opt.sq", 'if out[i].library and out[i].name=="Float.{r}"', 'if out[i].name=="Float.{r}"')], "range_programs::native_code_prints_the_same"),
    ("m43", "fusion: a program's own `filter` of `List` is taken for the library's",
     [("opt.sq", "if g>=funcs.len()or args.len()<2 or not funcs[g].library{", "if g>=funcs.len()or args.len()<2{")], "range_programs::native_code_prints_the_same"),
    ("m44", "fusion: a program's own `zip` of `List` is taken for the library's",
     [("opt.sq", "if g>=funcs.len()or zbad[v]or not funcs[g].library{", "if g>=funcs.len()or zbad[v]{"),
      ("opt.sq", "if h>=funcs.len()or not funcs[h].library or not(funcs[h].name", "if h>=funcs.len()or not(funcs[h].name")], "range_programs::native_code_prints_the_same"),
    ("m45", "ranges: a read of 4 bytes is said to have 31 bits", [("ranges.sq", "return((0,(1<<(8*w.size))-1),false)", "return((0,(1<<(8*w.size-1))-1),false)")],
     "range_programs::native_code_prints_the_same"),
    # The passes on functions with loops (`passcheck.sq`, parts 10 to 17).
    ("m46", "sum_loop: the comparison may be used after the loop",
     [("opt.sq", "if uses[i]!=3 or uses[c]!=1 or uses[x]!=1 or uses[nt]!=1 or", "if uses[i]!=3 or uses[x]!=1 or uses[nt]!=1 or")]),
    ("m47", "count_loop: the comparison may be used after the loop",
     [("opt.sq", "if uses[i]!=3 or uses[c]!=1 or uses[x]!=1 or uses[cond]!=1 or", "if uses[i]!=3 or uses[x]!=1 or uses[cond]!=1 or")]),
    ("m48", "version_loops: nothing bounds the counter of a loop that reads by constants",
     [("opt.sq", "if most>1 and pairs.is_empty()and", "if most<0 and pairs.is_empty()and")]),
    ("m49", "nested_sets: the test of the row comes after a trap in the index of the element",
     [("opt.sq", "if traps or not reads.is_empty(){", "if not reads.is_empty(){")]),
    ("m50", "ranges: x <= y leaves x below y",
     [("ranges.sq", "Le=>hi=min2(hi,y.1)", "Le=>hi=min2(hi,if y.1==BOT{BOT}else{y.1-1})")]),
    ("m51", "ranges: an index at most the length is in the list",
     [("ranges.sq", "good=true\nneed=false\n}\nLe=>good=true", "good=true\nneed=false\n}\nLe=>{\ngood=true\nneed=false\n}")]),
    ("m52", "ranges: a read says of its index what is only true after it",
     [("ranges.sq", "if h==b{self.place[r]<at}else", "if h==b{true}else")]),
    ("m53", "ranges: a branch says something of a block that others lead to too",
     [("ranges.sq", "if entries[to]==1 and to!=0{", "if to!=0{")]),
    ("m54", "ranges: U64, x >= k says that x - (k + 1) fits",
     [("ranges.sq", "Ge=>op==sir.SBin.Sub and e>=k\n", "Ge=>op==sir.SBin.Sub and e>=k-1\n")]),
    ("m55", "ranges: a quotient fits whatever the divisor is",
     [("ranges.sq", "if q.0> -1 or q.1< -1 or p.0>tlo[x]{", "if q.0> -1 or q.1< -1 or p.1>tlo[x]{")]),
    ("m56", "ranges: a parameter that falls keeps its lower end",
     [("ranges.sq", "if lo<s.lo[p]{\n", "if lo<s.lo[p]and lo>=0{\n")]),
    ("m57", "nonneg: a difference of two numbers from 0 up is from 0 up",
     [("opt.sq", "if op==sir.SBin.Add{\n// Each sum costs", "if op==sir.SBin.Add or op==sir.SBin.Sub{\n// Each sum costs")]),
    ("m58", "unchecked_indexing: the counter may fall",
     [("opt.sq", "some(s)=>{\nif s<1{\nreturn false\n}\n}\nnone=>return false", "some(_)=>{}\nnone=>return false")]),
    ("m59", "unchecked_indexing: another list than the one whose length is the bound",
     [("opt.sq", "if name==\"index\"and len_root(f,into,args[0],[],mut fuel3)==lroot{", "if name==\"index\"and len_root(f,into,args[0],[],mut fuel3)>=0{")]),
    ("m60", "len_root: a parameter that gets two lists has the length of the first",
     [("opt.sq", "root=r\n}else if root!=r{\nreturn v\n}", "root=r\n}")]),
    ("m61", "masked_indexing: t[p + j] with j one too many",
     [("opt.sq", "if below_len(f,i,list,j+1,floors,", "if below_len(f,i,list,j,floors,")]),
    ("m62", "masked_indexing: len > k is taken for len > k + 1",
     [("opt.sq", "Gt=>{\nat=t\nmin=k+1\n}", "Gt=>{\nat=t\nmin=k+2\n}")]),
    ("m63", "hoist: an operation that can trap moves out of the loop",
     [("opt.sq", "fn hoistable(f:sir.Func,inst:sir.Inst)->Bool{\nmatch inst{\nIBin(_,_,_)=>is_pure(f,inst)", "fn hoistable(f:sir.Func,inst:sir.Inst)->Bool{\nmatch inst{\nIBin(_,_,_)=>true")]),
    ("m64", "version_loops: the test asks for one element too few",
     [("opt.sq", "let kend=sh.1+(if name==\"F64x2.load\"or name==\"F64x2.store\"{2}else{1})", "let kend=sh.1+(if name==\"F64x2.load\"or name==\"F64x2.store\"{1}else{0})")]),
    ("m65", "version_loops, version_blocks: a row may be one shorter than its constant indexes need",
     [("opt.sq", "if pr.2==-3 and pr.3>kb{\nkb=pr.3\n}", "if pr.2==-3 and pr.3>kb{\nkb=pr.3-1\n}")]),
    ("m66", "version_blocks: no test before the block",
     [("opt.sq", "let cur=nest_guards(mut f,nest,b,slow,zero,-1,it,at)", "let cur=b")]),
    ("m67", "unswitch: both loops take the first way",
     [("opt.sq", "some(TBranch(_,_,_,e1,ea1))=>f.blocks[bmap[bb]].term=some(sir.Term.TJump(e1,ea1))", "some(TBranch(_,e1,ea1,_,_))=>f.blocks[bmap[bb]].term=some(sir.Term.TJump(e1,ea1))")]),
    ("m68", "unroll: x <= k taken for x < k",
     [("opt.sq", "}else if op==sir.SBin.Le{\nt=x<=bound", "}else if op==sir.SBin.Le{\nt=x<bound")]),
    ("m69", "cse: two reads of one list at two indexes are one",
     [("opt.sq", "key=((21*2+1)*nv+find(rep,args[0]))*nv+first_const(f,mut ints,find(rep,args[1]))", "key=((21*2+1)*nv+find(rep,args[0]))*nv")]),
    ("m70", "elemfld: a store to another element than the one that was read",
     [("opt.sq", "if n3!=\"List.set\"or x3.len()!=3 or x3[0]!=x1[0]or x3[1]!=x1[1]or x3[2]!=s{\ncontinue\n}\nlet et", "if n3!=\"List.set\"or x3.len()!=3 or x3[0]!=x1[0]or x3[2]!=s{\ncontinue\n}\nlet et")]),
    ("m71", "elem_cse: a read of one field stands for the other",
     [("opt.sq", "if e.0==r.0 and e.1==j and e.2==k{", "if e.0==r.0 and e.1==j{")]),
    ("m72", "cell_fwd: a store to another column gives the read its value",
     [("opt.sq", "if rr==r and cc==c{\nreturn(l,", "if rr==r{\nreturn(l,")]),
    ("m73", "dispatch: the last of two equal cases wins",
     [("opt.sq", "if not dup{\ncases.push((l.k,l.ok))\n}", "cases.insert(0,(l.k,l.ok))")]),
    ("m74", "switch_table: a value below the least case is not tested for",
     [("opt.sq", "var nonneg=ch\nmatch inst_of(f,x){", "var nonneg=ch or lo==0\nmatch inst_of(f,x){")]),
    ("m75", "rem_test: the mask is the power of two",
     [("opt.sq", "sir.Const.KInt(m0-1)", "sir.Const.KInt(m0)")]),
    ("m76", "vector_loops: nothing says that a stored list is as long as the loop",
     [("vecloop.sq", "let ok=f.push(cur,sir.Inst.IBin(sir.SBin.Le,n,room),types.Ty.TBool)", "let ok=f.push(cur,sir.Inst.IBin(sir.SBin.Le,zero,room),types.Ty.TBool)")]),
    ("m77", "cell_sink: of two stores to one row the last stays",
     [("opt.sq", "if cells[j]==cells[k]{\nlater=true", "if cells[j].0==cells[k].0{\nlater=true")]),
    ("m78", "cell_promote: a cell that the body stores goes on with its old value",
     [("opt.sq", "if cells[j]==keys[k]{\nv=stv[j]\n}", "if cells[j]==keys[k]and j>0{\nv=stv[j]\n}")]),
    ("m79", "params: a parameter that gets two values is the first",
     [("opt.sq", "if s!=a{\ntrivial=false\nbreak\n}", "if s!=a{\nbreak\n}")]),
    ("m80", "branch: a branch to one block with two lists of arguments passes the first",
     [("opt.sq", "if t1==t2 and a1==a2{\nnew=some(sir.Term.TJump(t1,a1))", "if t1==t2{\nnew=some(sir.Term.TJump(t1,a1))")]),
    ("m81", "cfg: an empty block that branches is passed on its other edge",
     [("opt.sq", "let pick=if bv{t1}else{t2}\nif pick==t{\nreturn none\n}\ntc=pick\ntargs=if bv{a1}else{a2}", "let pick=if bv{t2}else{t1}\nif pick==t{\nreturn none\n}\ntc=pick\ntargs=if bv{a2}else{a1}")]),
    ("m82", "iv: a negative dividend is shifted",
     [("opt_iv.sq", "let nonneg=fa.lo>=0\nif mut_bug or nonneg or exact{", "let nonneg=fa.lo>=-1\nif mut_bug or nonneg or exact{")]),
    ("m83", "gvn: a - b and b - a are one",
     [("opt_gvn.sq", "Sub=>mutant", "Sub=>true")]),
    ("m84", "sums: x < y taken for x <= y",
     [("opt_sum.sq", "Lt=>if taken{\"lt\"}else{\"ge\"}", "Lt=>if taken{\"le\"}else{\"ge\"}")]),
    ("m85", "thread_cond: an edge goes to the other target",
     [("opt.sq", "let pick=if passes&TMUT!=0{not j.2}else{j.2}", "let pick=not j.2")]),
    ("m86", "dce: an operation that can trap goes when nothing uses it",
     [("opt.sq", "if not is_pure(f,i){\nmark(v,mut live,mut work)\n}\n}\nDParam(_,_)=>{}\n}\n}\nmatch f.blocks[b].term{\nsome(TBranch(c,_,_,_,_))=>mark(c", "if not is_pure(f,i)and int_ty(f,v).is_none(){\nmark(v,mut live,mut work)\n}\n}\nDParam(_,_)=>{}\n}\n}\nmatch f.blocks[b].term{\nsome(TBranch(c,_,_,_,_))=>mark(c")]),
    ("m87", "ranges: a dividend that may be 0 or more is never negative",
     [("ranges.sq", "if p.0>=0{\nk=k|POS", "if p.1>=0{\nk=k|POS")]),
    ("m88", "inline: the place of a call inside a call is lost",
     [("opt.sq", "f.inlined_at(e.at,e.callee,outer)",
       "f.inlined_at(e.at,e.callee,call)")]),
    ("m89", "specialize: one copy for two closures",
     [("opt.sq", "key=\"{key}:{i}={h}\"\n}\n}\n_=>{}",
       "key=\"{key}:{i}\"\n}\n}\n_=>{}")]),
    ("m90", "guard_calls: every capture is the first",
     [("opt.sq", "\"closure_cap:{j}\",[c]),s.caps[i][j]",
       "\"closure_cap:0\",[c]),s.caps[i][j]")]),
    ("m91", "fuse: two stages that trap in different ways run element by element",
     [("opt.sq", "if traps>1 and(sets[k].len()!=1 or sets[k][0]!=key){",
       "if traps>9 and(sets[k].len()!=1 or sets[k][0]!=key){")]),
    ("m92", "fuse: any and all stop a stage before them that would trap later",
     [("opt.sq", "if(last==5 or last==6)and k<sets.len()-1{\nreturn false",
       "if(last==5 or last==6)and k<sets.len()-1 and traps>9{\nreturn false")]),
    ("m93", "fuse: a list that is used twice is not made",
     [("opt.sq", "and nondrop_uses(f,cur.src)==1{",
       "and nondrop_uses(f,cur.src)>=1{")]),
    ("m94", "pair_inline: the initial value of a fold is lost",
     [("opt.sq", "inline_call(mut f,b,k,args,funcs[g])\nany=true",
       "var given=args\nvar at=k\nif name.starts_with(\"List.fold[\"){\ngiven[1]=f.push(0,sir.Inst.IConst(sir.Const.KInt(0)),f.ty(args[1]))\nlet zero=f.blocks[0].insts.pop().unwrap()\nf.blocks[0].insts.insert(0,zero)\nif b==0{\nat+=1\n}\n}\ninline_call(mut f,b,at,given,funcs[g])\nany=true")]),
    ("m95", "pair_fuse: a zip is as long as its first list",
     [("opt.sq", "\"Int.wrap_add\",[ly,a])),at:at})",
       "\"Int.wrap_add\",[lx,a])),at:at})")]),
    ("m126", "pair_fuse: a read of one part of a pair reads the other list",
     [("opt.sq", "[if zip and k==1{ys}else{xs},i]",
       "[if zip and k==0{ys}else{xs},i]")]),
    ("m127", "pair_fuse: the word behind a struct in a flat pair is taken for the number of the part",
     [("opt.sq", "if elem_word(cx,et,k)==word and not cx.flat_tuple_struct_part(et,k){",
       "if k==word{")], "fuse_zip::a_loop_over_pairs_makes_no_list_of_them"),
    ("m96", "fold_pure_calls: the first argument stands for all",
     [("opt.sq", "for c in s.2{\nav.push(const_rv(c))",
       "for _c in s.2{\nav.push(const_rv(s.2[0]))")]),
    ("m97", "memoize: only the first argument is looked up",
     [("opt.sq", "for a in ps{\nlet x=memo_bin(",
       "for a in ps[0..1]{\nlet x=memo_bin("),
      ("opt.sq", "for i in 0..ps.len(){\nlet a=ps[i]\nlet next=f.new_block()",
       "for i in 0..1{\nlet a=ps[i]\nlet next=f.new_block()")]),
    ("m98", "memoize, same_calls: a function that prints is pure",
     [("opt.sq", "if not memo_builtin(name){\npure.set(i,false)",
       "if not memo_builtin(name)and name!=\"io.print\"{\npure.set(i,false)")]),
    ("m99", "same_calls: calls with other arguments are one",
     [("opt.sq", "key=\"{key} {first_const(f,mut ints,find(rep,a))}\"\n}\nmatch seen.get(key)",
       "key=\"{key} {f.ty(a)==f.ty(v)}\"\n}\nmatch seen.get(key)")]),
    ("m100", "clone_args: a parameter that gets two constants is the first",
     [("opt_clone.sq", "}else if ckeys[g][j]!=k{\ncstate[g].set(j,2)",
       "}else if ckeys[g][j]==\"\"{\ncstate[g].set(j,2)")]),
    ("m101", "clone_args: a copy for a constant that the recursion changes",
     [("opt_clone.sq", "if param_benefits_from_const(gf,i)and self_invariant_param(gf,g,i){",
       "if param_benefits_from_const(gf,i){"),
      ("opt_clone.sq", "if rargs[s.0]!=p0[s.0]{\nok=false",
       "if rargs[s.0]<0{\nok=false")]),
    ("m102", "tail: the call goes on with the old last argument",
     [("opt_tail.sq", "var ni:List[Int]=[]\nfor k in 0..blk.insts.len()-1{",
       "args[1]=hp[1]\nvar ni:List[Int]=[]\nfor k in 0..blk.insts.len()-1{")]),
    ("m103", "tail: a sum that can overflow becomes a loop",
     [("opt_tail.sq", "if k>=0 and k<=c_tail and(base_info.0 or base_info.1<=rec_min-c_tail){",
       "if k>=0{")]),
    ("m104", "array_expand: the last element is the first",
     [("opt.sq", "sir.Inst.ITupleGet(a,j),elem)",
       "sir.Inst.ITupleGet(a,if j+1==n{0}else{j}),elem)")]),
    ("m105", "sroa: a field that stays is the first one",
     [("opt.sq", "SQ(j)=>args.push(qs_of[pi][j])",
       "SQ(_)=>args.push(qs_of[pi][0])")]),
    ("m106", "vsplit: a second field reads the first",
     [("opt.sq", "rep.set(fu.0,qs[kk+n])",
       "rep.set(fu.0,qs[if f.ty(qs[kk])==f.ty(fu.0){kk}else{kk+n}])")]),
    ("m107", "list_sroa: a store goes to the first element",
     [("opt.sq", "some(k)=>es.set(k,xs[2])\nnone=>{}\n}\nelems.set(v,es)",
       "some(_)=>es.set(0,xs[2])\nnone=>{}\n}\nelems.set(v,es)")]),
    ("m108", "lit_list: every element is the first",
     [("opt.sq", "rep.set(v,es[k])\nhit=true",
       "rep.set(v,es[0])\nhit=true")]),
    ("m109", "flat_pops: the list that stays is the pair that `remove` gives",
     [("opt.sq", "sir.Inst.IBuiltin(\"List.drop_at\",[xs,at]))",
       "sir.Inst.IBuiltin(\"List.remove\",[xs,at]))")]),
    ("m110", "compact: a place is lost",
     [("opt.sq", "def:sir.ValueDef.DInst(remap_inst(i,map)),at:vd.at})",
       "def:sir.ValueDef.DInst(remap_inst(i,map)),at:0})")]),
    ("m111", "tree_vector_loop: the lanes are added in another order",
     [("vecloop.sq", "if passes&VMUT_TREE!=0{",
       "if passes&VMUT_TREE==0{")]),
    ("m112", "nonneg: the sums are not counted (indexes)",
     [("opt.sq", "fuel-=1\nreturn fuel>=0 and nonneg(f,into,a,seen,mut fuel)and nonneg(f,into,b,seen,mut fuel)",
       "return fuel>=0 and nonneg(f,into,a,seen,mut fuel)and nonneg(f,into,b,seen,mut fuel)")], "opt_drawn::a_chain_of_sums_compiles_in_linear_time"),
    ("m113", "nonneg: the sums are not counted (vector loops)",
     [("vecloop.sq", "fuel-=1\nreturn fuel>=0 and nonneg(f,a,seen,mut fuel)and nonneg(f,b,seen,mut fuel)",
       "return fuel>=0 and nonneg(f,a,seen,mut fuel)and nonneg(f,b,seen,mut fuel)")], "opt_drawn::a_chain_of_sums_compiles_in_linear_time"),
    ("m114", "native: the vector store writes a list that others hold",
     [("codegen.sq", "let lr=self.src(args[0],RCX)\nself.a.alu_mi(x64.ALU_CMP,B64,x64.mem_base(lr,0),1)\nself.a.jcc(x64.CC_NE,slow)\nself.store(v,lr)\nself.a.bind(back)\nl=self.src(v,RCX)",
       "let lr=self.src(args[0],RCX)\nself.a.alu_mi(x64.ALU_CMP,B64,x64.mem_base(lr,0),1)\nself.a.jcc(x64.CC_S,slow)\nself.store(v,lr)\nself.a.bind(back)\nl=self.src(v,RCX)")], "opt_drawn::drawn_programs_do_natively_what_the_interpreter_says"),
    ("m115", "native: the vector subtraction adds",
     [("codegen.sq", "\"sub\"=>x64.Vop.VSub",
       "\"sub\"=>x64.Vop.VAdd")], "opt_drawn::drawn_programs_do_natively_what_the_interpreter_says"),
    ("m116", "native: a push writes a list that others hold",
     [("codegen.sq", "self.later(slow,Cold.CoCall(h.list_push,[args[0],args[1]],[RtArg.RtImm(heap)],v,back))\n}\nself.test_owners(v,lr,slow)\nself.a.load(B64,RCX,x64.mem_base(lr,8))\nself.a.alu_rm(x64.ALU_CMP,B64,RCX,x64.mem_base(lr,16))",
       "self.later(slow,Cold.CoCall(h.list_push,[args[0],args[1]],[RtArg.RtImm(heap)],v,back))\n}\nself.a.load(B64,RCX,x64.mem_base(lr,8))\nself.a.alu_rm(x64.ALU_CMP,B64,RCX,x64.mem_base(lr,16))")], "opt_drawn::drawn_programs_do_natively_what_the_interpreter_says"),
    ("m117", "native: a load is borrowed from an object that is gone",
     [("rc.sq", "if s>=0 and good[u]and not(not_owned.contains(s)or live.contains(s)or bor.contains(s)){\ngood.set(u,false)",
       "if s>=0 and good[u]and not(not_owned.contains(s)or live.contains(s)or bor.contains(s)or true){\ngood.set(u,false)")], "opt_drawn::drawn_programs_do_natively_what_the_interpreter_says"),
    ("m118", "flat_swaps: a row changes places with itself",
     [("opt.sq", "\"List.swap_rows\",[xs,first.1,last.1]",
       "\"List.swap_rows\",[xs,first.1,first.1]")]),
    ("m119", "flat_tuples: a word of a row is the one behind it",
     [("opt_flat.sq", "let k_off=if mutant{(rd.1+1)%fw}else{rd.1}",
       "let k_off=if not mutant{(rd.1+1)%fw}else{rd.1}")]),
    ("m120", "flatrows: every field is the first",
     [("opt.sq", "let nm=if name==\"index\"and j==0{\"List.fld.0\"}else{\"List.fldu.{j}\"}\nf.values.push(sir.ValueData{ty:fts[j]",
       "let nm=if name==\"index\"and j==0{\"List.fld.0\"}else{\"List.fldu.{if fts[j]==fts[0]{0}else{j}}\"}\nf.values.push(sir.ValueData{ty:fts[j]")]),
    ("m121", "row_args: the fields of a struct are turned by one",
     [("opt_row.sq", "if mutant and(taken or held)and parts.len()>1{",
       "if(taken or held)and parts.len()>1{")]),
    ("m122", "flat_pops: an insert goes to the end",
     [("opt.sq", "\"List.insert_at\",[xs,at,put]",
       "\"List.push\",[xs,put]")]),
    ("m123", "native: a row that is stored without an object goes into a list that others hold",
     [("codegen.sq", "let jr=self.src(args[1],RCX)\nself.a.alu_mi(x64.ALU_CMP,B64,x64.mem_base(lr,0),1)\nself.a.jcc(x64.CC_NE,slow)\nif not self.checked.contains((args[0],args[1])){\nself.a.alu_rm(x64.ALU_CMP,B64,jr,x64.mem_base(lr,8))",
       "let jr=self.src(args[1],RCX)\nif not self.checked.contains((args[0],args[1])){\nself.a.alu_rm(x64.ALU_CMP,B64,jr,x64.mem_base(lr,8))")], "opt_drawn::drawn_programs_do_natively_what_the_interpreter_says"),
    ("m124", "native: a row store from an object writes a list that others hold",
     [("codegen.sq", "self.later(slow,Cold.CoCallKeep(h.fl_set,slice(args,0,3),[RtArg.RtImm(fw)],v,back))\nself.test_owners(v,lr,slow)\n",
       "self.later(slow,Cold.CoCallKeep(h.fl_set,slice(args,0,3),[RtArg.RtImm(fw)],v,back))\n")], "opt_drawn::drawn_programs_do_natively_what_the_interpreter_says"),
    ("m125", "flat_swaps: the second element may be read after the first store",
     [("opt.sq", "if insts.index_of(x).unwrap_or(-1)>insts.index_of(last.0).unwrap_or(-1){\ncontinue\n}\n",
       "")]),
]


def run(cmd, cwd=None, timeout=900):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return -999, "", "timed out"


def mutant(seed, work, m):
    name, what, edits = m[0], m[1], m[2]
    exh_test = m[3] if len(m) > 3 else None
    dst = os.path.join(work, name)
    shutil.copytree(os.path.join(ROOT, "selfhost"), dst, ignore=shutil.ignore_patterns("target"))
    for file, old, new in edits:
        path = os.path.join(dst, "src", file)
        text = open(path, "rb").read().decode("utf-8")
        if text.count(old) != 1:
            return name, what, "BROKEN", f"the edit of {file} matches {text.count(old)} times: {old[:60]!r}"
        open(path, "wb").write(text.replace(old, new).encode("utf-8"))
    exe = os.path.join(dst, "m.exe" if os.name == "nt" else "m")
    code, out, err = run([seed, "build", "-o", exe], cwd=dst)
    if code != 0:
        return name, what, "BROKEN", "the mutant does not build: " + (out + err)[:300]
    if exh_test:
        binary, _, test = exh_test.rpartition("::")
        binary = binary or "opt_exh"
        env = dict(os.environ)
        env["SIQ"] = exe
        p = subprocess.run(
            ["cargo", "test", "--release", "--offline", "--test", binary, "--", test, "--exact"],
            cwd=os.path.join(ROOT, "compiler"), env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=1800,
        )
        verdict = "CAUGHT" if p.returncode != 0 else "SURVIVED"
        detail = f"{binary}::{test} exit={p.returncode}"
        if "running 1 test" not in p.stdout.decode("utf-8", "replace"):
            verdict, detail = "BROKEN", f"{binary}::{test} did not run"
        shutil.rmtree(dst, ignore_errors=True)
        return name, what, verdict, detail
    fails, crashed, loose = [], [], ""
    for k in range(PARTS):
        code, out, err = run([exe, "selfcheck-opt", "part", str(k)], timeout=300)
        lines = out.splitlines()
        fails += [l for l in lines if l.startswith("FAIL")]
        if code != 0:
            crashed.append(f"part {k}: {(err.strip().splitlines() or ['?'])[0]}")
        loose += "".join(l for l in lines if "interval pairs" in l and "range_add: 0 wider than exact, 0 none though it fits; range_mul: 0 wider than exact, 0 none though it fits" not in l)
    result = []
    if fails:
        result.append(f"{len(fails)} FAIL lines, first: {fails[0][:110]}")
    if crashed:
        result.append("ended with a trap: " + "; ".join(crashed))
    if loose:
        result.append("precision changed (info line, asserted by opt_exh.rs)")
    oracle = ""
    if not fails and not crashed:
        code, out, err = run([sys.executable, "-I", os.path.join(HERE, "opt_oracle.py"), "--siq", exe, "--quick"], timeout=900)
        if code != 0:
            oracle = "the Python oracle fails: " + ((out + err).strip().splitlines() or ["?"])[-1][:110]
            result.append(oracle)
    # A trap inside a part is a failure the driver of `opt_exh.rs` reports as a `FAIL part K ended ...` line; a change of precision is
    # the assertion on the interval line there.
    verdict = "CAUGHT" if (fails or oracle or crashed or loose) else "SURVIVED"
    shutil.rmtree(dst, ignore_errors=True)
    return name, what, verdict, "; ".join(result)


def check():
    bad = 0
    for m in MUTANTS:
        for file, old, _ in m[2]:
            n = open(os.path.join(ROOT, "selfhost", "src", file), "rb").read().decode("utf-8").count(old)
            if n != 1:
                bad += 1
                print(f"{m[0]}: the edit of {file} matches {n} times: {old[:60]!r}")
    print(f"{len(MUTANTS)} mutants, {bad} edits that do not match once")
    return 1 if bad else 0


def main(argv):
    if argv == ["--check"]:
        return check()
    seed = work = None
    jobs = 3
    only = None
    i = 0
    while i < len(argv):
        if argv[i] == "--seed":
            seed = os.path.abspath(argv[i + 1]); i += 2
        elif argv[i] == "--work":
            work = os.path.abspath(argv[i + 1]); i += 2
        elif argv[i] == "--jobs":
            jobs = int(argv[i + 1]); i += 2
        elif argv[i] == "--only":
            only = argv[i + 1].split(","); i += 2
        else:
            print(__doc__); return 2
    if not seed or not work:
        print(__doc__); return 2
    os.makedirs(work, exist_ok=True)
    chosen = [m for m in MUTANTS if only is None or m[0] in only]
    counts = {}
    with concurrent.futures.ThreadPoolExecutor(jobs) as ex:
        for name, what, verdict, detail in ex.map(lambda m: mutant(seed, work, m), chosen):
            counts[verdict] = counts.get(verdict, 0) + 1
            print(f"{name} {verdict:14} {what}: {detail}", flush=True)
    print("summary: " + ", ".join(f"{v} {n}" for v, n in sorted(counts.items())) + f" of {len(chosen)}")
    return 0 if set(counts) <= {"CAUGHT"} else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
