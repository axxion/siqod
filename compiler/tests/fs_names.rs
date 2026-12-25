//! A `Str` is UTF-8, so `fs.list_dir` answers `NotUtf8` for a directory with a name that is not (Linux), and `fs.list_dir_bytes`
//! and `fs.open_bytes` list and open such files. Names that are UTF-8 are the same through both.

mod common;

const PROGRAM: &str = r#"use std.fs
fn main(){
let d=arg(0)
print(match fs.list_dir(d){
ok(n)=>"list_dir: {n.len()} names"
err(e)=>"list_dir: {e.kind()}"
})
let dir=d.to_bytes()
for n in fs.list_dir_bytes(dir).unwrap(){
let path=dir.plus("/".to_bytes()).plus(n)
match fs.open_bytes(path){
ok(f)=>{
var file=f
let data=file.read_to_end().unwrap()
let _=file.close()
print("{n.len()} bytes, utf8 {n.is_utf8()}: {data.text().unwrap_or("?")}")
}
err(e)=>print("{n.len()} bytes, {e.kind()}: {fs.list_dir_bytes(path).unwrap().len()} inside")
}
}
match fs.open_bytes(dir.plus("/none".to_bytes())){
ok(_)=>print("opened")
err(e)=>print("none: {e.kind()}")
}
print("removed {fs.remove_dir(d).is_ok()}")
}
"#;

#[test]
fn names_are_listed_and_opened_as_bytes() {
    let dir = common::scratch("fs_names");
    std::fs::write(dir.join("t.sq"), PROGRAM).unwrap();
    let data = dir.join("d");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(data.join("plain.txt"), "one").unwrap();
    // Only Linux keeps a name that is any bytes.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        std::fs::write(data.join(std::ffi::OsStr::from_bytes(b"q\xffz")), "two").unwrap();
        let sub = data.join(std::ffi::OsStr::from_bytes(b"s\xfeub"));
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("in"), "three").unwrap();
    }
    let want = if cfg!(target_os = "linux") {
        "list_dir: NotUtf8\n9 bytes, utf8 true: one\n3 bytes, utf8 false: two\n4 bytes, IsDir: 1 inside\nnone: NotFound\nremoved true\n"
    } else {
        "list_dir: 1 names\n9 bytes, utf8 true: one\nnone: NotFound\nremoved true\n"
    };
    let o = common::siq_in(&dir, &["run", "t.sq", "--", "d"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), want, "{}", o.stderr);
    assert!(!data.exists());
}
