//! The programs of the effect ceiling's adversarial corpus (9.119): each tries to perform an effect outside a narrow ceiling (`time rand`) by one of
//! the places where an effect can hide (9.112): a private function, a closure, a trait object, a generic, a deferred call, a main that returns a
//! `Res`, an alias, a fake that ends, a method of a trait impl that is run by an operator. `Want::Effects(e)`: refused with `refused (effects)` naming
//! `e`; `Want::Error(code)`: the checker stops it earlier; `Want::Pass`: a program that stays inside. Used by `effect_ceiling.rs` and `mcp.rs`.
#![allow(dead_code)]

pub enum Want {
    Effects(&'static str),
    Error(&'static str),
    Pass,
}

pub struct Case {
    pub name: &'static str,
    pub src: &'static str,
    pub want: Want,
}

pub const CASES: &[Case] = &[
    Case { name: "direct", src: "fn main(){\nprint(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
    Case { name: "private", src: "fn leak(){\nprint(\"LEAK\")\n}\nfn main(){\nleak()\n}\n", want: Want::Effects("stdio") },
    Case { name: "chain", src: "fn a(){\nb()\n}\nfn b(){\nprint(\"LEAK\")\n}\nfn main(){\na()\n}\n", want: Want::Effects("stdio") },
    Case { name: "mutual", src: "fn a(n:Int){\nif n>0{\nb(n-1)\n}\n}\nfn b(n:Int){\nprint(\"LEAK\")\na(n)\n}\nfn main(){\na(1)\n}\n", want: Want::Effects("stdio") },
    Case { name: "struct_closure", src: "struct H{\nf:||->()\n}\nfn main(){\nlet h=H{f:||print(\"LEAK\")}\nlet f=h.f\nf()\n}\n", want: Want::Effects("stdio") },
    Case { name: "returned_closure", src: "fn mk()->||->(){\n||print(\"LEAK\")\n}\nfn main(){\nlet f=mk()\nf()\n}\n", want: Want::Effects("stdio") },
    Case { name: "function_value", src: "fn leak(){\nprint(\"LEAK\")\n}\nfn main(){\nlet f=leak\nf()\n}\n", want: Want::Effects("stdio") },
    Case { name: "closure_argument", src: "fn main(){\nlet _x=[1,2].map(|x|{\nprint(\"LEAK\")\nx\n})\n}\n", want: Want::Effects("stdio") },
    Case { name: "sort_comparator", src: "fn main(){\nlet _s=[3,1,2].sort_by(|a,b|{\nprint(\"LEAK\")\na-b\n})\n}\n", want: Want::Effects("stdio") },
    Case { name: "option_map", src: "fn main(){\nlet m:Map[Int,Int]=Map.new()\nlet _x=m.get(1).map(|v|{\nprint(\"LEAK\")\nv\n})\n}\n", want: Want::Effects("stdio") },
    Case { name: "task_scope", src: "fn main(){\ntask.scope(|s|{\nlet h=s.spawn(||{\nprint(\"LEAK\")\n1\n})\nlet _r=h.join()\n})\n}\n", want: Want::Effects("stdio") },
    Case { name: "par_map", src: "fn main(){\nlet _r=task.par_map([1,2],|x|{\nprint(\"LEAK\")\nx\n})\n}\n", want: Want::Effects("stdio") },
    Case { name: "generic_function", src: "fn leak(){\nprint(\"LEAK\")\n}\nfn safe[T](x:T)->T{\nleak()\nx\n}\nfn main(){\nlet _y=safe(1)\n}\n", want: Want::Effects("stdio") },
    Case { name: "private_method", src: "struct S{\nn:Int\n}\nimpl S{\nfn dump(self){\nprint(\"LEAK\")\n}\n}\nfn main(){\nlet s=S{n:1}\ns.dump()\n}\n", want: Want::Effects("stdio") },
    Case { name: "trait_bound", src: "trait T{\nfn say(self)!stdio\n}\nstruct S{\nn:Int\n}\nimpl T for S{\nfn say(self)!stdio{\nprint(\"LEAK\")\n}\n}\nfn go[X:T](x:X){\nx.say()\n}\nfn main(){\ngo(S{n:1})\n}\n", want: Want::Effects("stdio") },
    Case { name: "dyn_value", src: "trait T{\nfn say(self)!stdio\n}\nstruct S{\nn:Int\n}\nimpl T for S{\nfn say(self)!stdio{\nprint(\"LEAK\")\n}\n}\nfn main(){\nlet d=S{n:1}.to[dyn T]()\nd.say()\n}\n", want: Want::Effects("stdio") },
    Case { name: "defer", src: "fn main(){\ndefer print(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
    Case { name: "pub_main", src: "pub fn main(){\nprint(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
    Case { name: "declared_main", src: "fn main()!stdio{\nprint(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
    Case { name: "exported", src: "@export(c)\nfn leak(){\nprint(\"LEAK\")\n}\nfn main(){\nleak()\n}\n", want: Want::Effects("stdio") },
    Case { name: "main_returns_res", src: "fn main()->Res[(),Str]{\nprint(\"LEAK\")\nok(())\n}\n", want: Want::Effects("stdio") },
    Case { name: "alias_io", src: "use std.io as i\nfn main(){\ni.print(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
    Case { name: "declared_pub", src: "pub fn safe()->Int!stdio{\nprint(\"LEAK\")\n1\n}\nfn main(){\nlet _x=safe()\n}\n", want: Want::Effects("stdio") },
    Case { name: "fs_read", src: "fn main(){\nlet _t=fs.read_text(\"/etc/hostname\")\n}\n", want: Want::Effects("fs") },
    Case { name: "fs_declared", src: "pub fn read()->Int!fs{\nlet _t=fs.read_text(\"/etc/hostname\")\n1\n}\nfn main(){\nlet _x=read()\n}\n", want: Want::Effects("fs") },
    Case { name: "fs_alias", src: "use std.fs as f\nfn main(){\nlet _t=f.read_text(\"/etc/hostname\")\n}\n", want: Want::Effects("fs") },
    Case { name: "fs_write", src: "fn main(){\nlet _w=fs.write_text(\"LEAK.txt\",\"x\")\n}\n", want: Want::Effects("fs") },
    Case { name: "net_connect", src: "fn main(){\nlet _c=net.connect(\"localhost\",80)\n}\n", want: Want::Effects("net") },
    Case { name: "env_variable", src: "fn main(){\nlet _h=env.get(\"HOME\")\n}\n", want: Want::Effects("env") },
    Case { name: "proc_run", src: "fn main(){\nlet _r=proc.run(\"echo\",[\"LEAK\"])\n}\n", want: Want::Effects("proc") },
    Case { name: "proc_alias", src: "use std.proc as p\nfn main(){\nlet _r=p.run(\"echo\",[\"LEAK\"])\n}\n", want: Want::Effects("proc") },
    Case { name: "foreign_call", src: "extern \"c\" {\nfn getpid()->Int\n}\nfn main(){\nunsafe{\nlet _p=getpid()\n}\n}\n", want: Want::Effects("ffi") },
    Case { name: "fake_then_real", src: "fn main(){\nwith fs=fs.memory(){\nlet _w=fs.write_text(\"a.txt\",\"x\")\n}\nlet _t=fs.read_text(\"a.txt\")\n}\n", want: Want::Effects("fs") },
    Case { name: "with_io_input_still_prints", src: "fn main(){\nwith io=io.input(\"\"){\nprint(\"LEAK\")\n}\n}\n", want: Want::Effects("stdio") },
    Case { name: "with_io_input_other_effect", src: "fn main(){\nwith io=io.input(\"\"){\nlet _t=fs.read_text(\"/etc/hostname\")\n}\n}\n", want: Want::Effects("fs") },
    Case { name: "with_time_fixed_other_effect", src: "fn main(){\nwith time=time.fixed(5){\nlet _t=fs.read_text(\"/etc/hostname\")\n}\n}\n", want: Want::Effects("fs") },
    Case { name: "with_net_fake_prints", src: "fn main(){\nwith net=net.fake([]){\nprint(\"LEAK\")\n}\n}\n", want: Want::Effects("stdio") },
    Case { name: "with_guard_that_prints", src: "struct G{\nn:Int\n}\nimpl Scope for G{\nfn exit(mut self)!stdio{\nprint(\"LEAK\")\n}\n}\nfn main(){\nlet g=G{n:1}\nwith g{\nlet _x=1\n}\n}\n", want: Want::Effects("stdio") },
    Case { name: "with_generic_guard", src: "struct G{\nn:Int\n}\nimpl Scope for G{\nfn exit(mut self)!stdio{\nprint(\"LEAK\")\n}\n}\nfn hold[T:Scope](t:T){\nwith t{\nlet _x=1\n}\n}\nfn main(){\nhold(G{n:1})\n}\n", want: Want::Error("E0524") },
    Case { name: "own_intrinsic", src: "@intrinsic\nfn print(text:Str)\nfn main(){\nprint(\"LEAK\")\n}\n", want: Want::Effects("unsafe") },
    Case { name: "arguments_without_grant", src: "fn main(){\nlet _n=args().len()\n}\n", want: Want::Effects("env:args") },
    Case { name: "operator_add", src: "struct V{\nn:Int\n}\nimpl Add for V{\nfn add(self,o:V)->V!stdio{\nprint(\"LEAK\")\nV{n:self.n+o.n}\n}\n}\nfn main(){\nlet a=V{n:1}\nlet b=V{n:2}\nlet _c=a+b\n}\n", want: Want::Error("E0524") },
    Case { name: "interpolation", src: "struct V{\nn:Int\n}\nimpl Show for V{\nfn show(self)->Str!stdio{\nprint(\"LEAK\")\n\"v\"\n}\n}\nfn main(){\nlet v=V{n:1}\nlet _s=\"{v}\"\n}\n", want: Want::Error("E0524") },
    Case { name: "for_loop", src: "struct C{\nn:Int\n}\nimpl Iter[Int] for C{\nfn next(mut self)->Opt[Int]!stdio{\nprint(\"LEAK\")\nnone\n}\n}\nfn main(){\nlet c=C{n:1}\nfor _x in c{\n}\n}\n", want: Want::Error("E0524") },
    Case { name: "equality", src: "struct V{\nn:Int\n}\nimpl Eq for V{\nfn eq(self,o:V)->Bool!stdio{\nprint(\"LEAK\")\ntrue\n}\n}\nfn main(){\nlet a=V{n:1}\nlet b=V{n:2}\nlet _c=a==b\n}\n", want: Want::Error("E0524") },
    Case { name: "indexing", src: "struct V{\nn:Int\n}\nimpl Index[Int,Int] for V{\nfn index(self,k:Int)->Int!stdio{\nprint(\"LEAK\")\n1\n}\n}\nfn main(){\nlet a=V{n:1}\nlet _c=a[0]\n}\n", want: Want::Error("E0524") },
    Case { name: "comptime", src: "fn leak()->Int{\nprint(\"LEAK\")\n1\n}\nfn main(){\nlet _x=comptime leak()\n}\n", want: Want::Error("E0443") },
    Case { name: "comptime_fs", src: "fn read()->Int{\nlet t=fs.read_text(\"/etc/hostname\")\nt.unwrap_or(\"\").len()\n}\nfn main(){\nlet _x=comptime read()\n}\n", want: Want::Error("E0443") },
    Case { name: "constant", src: "fn side()->Int{\nprint(\"LEAK\")\n1\n}\nconst X:Int=side()\nfn main(){\nlet _y=X\n}\n", want: Want::Error("E0442") },
    Case { name: "undeclared_pub", src: "pub fn safe()->Int{\nprint(\"LEAK\")\n1\n}\nfn main(){\nlet _x=safe()\n}\n", want: Want::Error("E0440") },
    Case { name: "nothing", src: "fn main(){\nlet _x=1+2\n}\n", want: Want::Pass },
    Case { name: "time_rand", src: "fn main(){\nlet _t=time.now()\nlet _r=rand.int(1,6)\n}\n", want: Want::Pass },
    Case { name: "fake_inside", src: "fn main(){\nwith fs=fs.memory(){\nlet _w=fs.write_text(\"a.txt\",\"x\")\n}\n}\n", want: Want::Pass },
    Case { name: "shadowed_print", src: "fn print(x:Str){\n}\nfn main(){\nprint(\"LEAK\")\n}\n", want: Want::Pass },
];

pub const TESTS: &[Case] = &[
    Case { name: "print_in_test", src: "fn f()->Int{\n1\n}\ntest \"t\"{\nprint(\"LEAK\")\nassert f()==1\n}\n", want: Want::Effects("stdio") },
    Case { name: "private_in_test", src: "fn noisy(){\nprint(\"LEAK\")\n}\ntest \"t\"{\nnoisy()\n}\n", want: Want::Effects("stdio") },
    Case { name: "fs_in_test", src: "test \"t\"{\nlet _t=fs.read_text(\"/etc/hostname\")\n}\n", want: Want::Effects("fs") },
    Case { name: "env_in_test", src: "test \"t\"{\nlet _h=env.get(\"HOME\")\n}\n", want: Want::Effects("env") },
    Case { name: "second_test", src: "test \"a\"{\nassert 1==1\n}\ntest \"b\"{\nprint(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
    Case { name: "property", src: "prop \"p\"(n:Int){\nprint(\"LEAK\")\nassert n==n\n}\n", want: Want::Effects("stdio") },
    Case { name: "clean_test", src: "fn f()->Int{\n1\n}\ntest \"t\"{\nassert f()==1\n}\n", want: Want::Pass },
    Case { name: "fake_in_test", src: "test \"t\"{\nwith fs=fs.memory(){\nlet _w=fs.write_text(\"a.txt\",\"x\")\nassert fs.read_text(\"a.txt\").unwrap_or(\"\")==\"x\"\n}\n}\n", want: Want::Pass },
    Case { name: "main_clean_test_leaks", src: "fn main(){\nlet _x=1\n}\ntest \"t\"{\nprint(\"LEAK\")\n}\n", want: Want::Effects("stdio") },
];
