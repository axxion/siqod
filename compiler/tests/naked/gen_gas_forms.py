# Writes `gas_forms.txt` (`text|bytes` of GNU `as --64 -O0` in Intel syntax, one instruction after the other) for the test "naked bytes against GNU as" in `selfhost/src/nakedasm.sq`.
# Run where GNU binutils is: `python3 gen_gas_forms.py DIR -O0` (writes DIR/table.txt). A form that the naked assembler writes in another encoding of the same instruction gets its own bytes in a third column.
import subprocess, sys, os, tempfile
REGS=["rax","rcx","rdx","rbx","rsp","rbp","rsi","rdi","r8","r9","r10","r11","r12","r13","r14","r15"]
def fmt(n):
    return str(n) if n<0 or n<10 else hex(n)
forms=[]   # (ours, gas)
def add(ours,gas=None):
    forms.append((ours,gas or ours))
# register to register
for i,a in enumerate(REGS):
    for j,b in enumerate(REGS):
        add(f"mov {a}, {b}")
for op in ["add","sub","and","or","xor","cmp","test"]:
    for i,a in enumerate(REGS):
        for j,b in enumerate(REGS):
            if (i*7+j)%5==0 or i==j:
                add(f"{op} {a}, {b}")
for r in REGS:
    add(f"push {r}"); add(f"pop {r}"); add(f"call {r}"); add(f"jmp {r}")
disps=[0,1,-1,8,-8,127,128,-128,-129,255,256,0x7FFFFFFF,-0x80000000,0x12345678]
def mem(b,d):
    if d==0: return f"[{b}]"
    return f"[{b} + {d}]" if d>0 else f"[{b} - {-d}]"
bases=REGS
for b in bases:
    for d in disps:
        m=mem(b,d)
        for r in ["rax","r9"]:
            add(f"mov {r}, {m}"); add(f"mov {m}, {r}"); add(f"lea {r}, {m}")
        add(f"add rcx, {m}"); add(f"cmp r12, {m}"); add(f"xor rdx, {m}")
imms=[0,1,127,128,-1,-128,-129,0x7FFFFFFF,-0x80000000]
for b in ["rax","rsp","rbp","r12","r13","r15"]:
    for d in [0,8,-8,0x100]:
        m=mem(b,d)
        for v in imms:
            add(f"mov {m}, {v}", f"mov qword ptr {m}, {v}")
            for op in ["add","sub","and","or","xor","cmp"]:
                if v in (0,127,-129,0x7FFFFFFF):
                    add(f"{op} {m}, {v}", f"{op} qword ptr {m}, {v}")
for r in ["rax","rsp","r8","r15"]:
    for v in imms:
        for op in ["add","sub","and","or","xor","cmp"]:
            add(f"{op} {r}, {v}")
for r in ["rax","rcx","rsp","r8","r13","r15"]:
    for v in [0,1,127,128,0x7FFFFFFF,0x80000000,0xFFFFFFFF,-1,-0x80000000,-0x80000001,0x100000000,0xFFFFFFFF80000000,0x7FFFFFFFFFFFFFFF,0x8000000000000000,0xFFFFFFFFFFFFFFFF,999999999999999999,-999999999999999999]:
        s=hex(v) if v>=0 else "-"+hex(-v)
        add(f"mov {r}, {s}")
for r in ["rax","rbx","r8","r15"]:
    for op in ["shl","shr","sar"]:
        for n in [0,1,2,7,8,31,32,63]:
            add(f"{op} {r}, {n}")
for r in ["rax","rcx","rsp","rbp","r9","r12","r13"]:
    for off in [0,8,0xA0,0x7FFFFFFF]:
        add(f"mov gs:[{hex(off)}], {r}"); add(f"mov {r}, gs:[{hex(off)}]")
for i,r in enumerate(REGS):
    for k,sg in enumerate(["es","cs","ss","ds","fs","gs"]):
        add(f"mov {r}, {sg}")
for t in ["swapgs","sysretq","iretq","retfq","ret","ud2","nop","cld","int3","lfence","mfence","sfence","syscall","cli","sti","hlt"]:
    add(t, {"sysretq":"sysretq","retfq":"lretq"}.get(t,t))
# the file: label before each instruction
src=[".intel_syntax noprefix",".text"]
for k,(o,g) in enumerate(forms):
    src.append(f"L{k}:"); src.append("  "+g)
src.append("Lend:")
d=sys.argv[1]
open(d+"/f.s","w").write("\n".join(src)+"\n")
opt=sys.argv[2:]
r=subprocess.run(["as","--64"]+opt+["-o",d+"/f.o",d+"/f.s"],capture_output=True,text=True)
if r.returncode: print(r.stderr[:3000]); sys.exit(1)
subprocess.run(["objcopy","-O","binary","-j",".text",d+"/f.o",d+"/f.bin"],check=True)
nm=subprocess.run(["nm","--defined-only",d+"/f.o"],capture_output=True,text=True,check=True).stdout
addr={}
for line in nm.splitlines():
    p=line.split()
    addr[p[2]]=int(p[0],16)
data=open(d+"/f.bin","rb").read()
out=[]
for k,(o,g) in enumerate(forms):
    a=addr[f"L{k}"]; e=addr["Lend"] if k==len(forms)-1 else addr[f"L{k+1}"]
    out.append(f"{o}|{data[a:e].hex().upper()}")
open(d+"/table.txt","w").write("\n".join(out)+"\n")
print(len(forms),"forms")
