# Topic: ui (Elm architecture)

A program is a model (any value), a message type, `update` and `view`. `view(model)` returns a tree value (`ui.Node[Msg]`), widgets hold the message they send, `update(model,msg)` returns the next model, and `ui.run` shows the view again. No widget changes anything itself.

```siqod
use pkg.ui
enum Msg{
Name(Str)
Greet
}
struct Model{
name:Str
greeting:Str
}
fn update(m:Model,msg:Msg)->Model{
match msg{
Name(s)=>Model{name:s,greeting:m.greeting}
Greet=>Model{name:m.name,greeting:"Hello, {m.name}"}
}
}
fn view(m:Model)->ui.Node[Msg]{
var kids=[ui.input("Name",m.name,|s|Msg.Name(s)),ui.enabled(m.name!="",ui.button("Greet",Msg.Greet))]
if m.greeting!=""{kids.push(ui.text(m.greeting))}
ui.col(kids)
}
ui.run(ui.app(Model{name:"",greeting:""},update,view))
```

```
ui.text(s)   ui.image(alt)   ui.spacer()   ui.button(label,msg)   ui.back(title,msg)
ui.toggle(label,on:Bool,|b|Msg.X(b))    ui.input(label,value:Str,|s|Msg.X(s))    ui.stepper(label,n,lo,hi,|n|Msg.X(n))
ui.row(kids)  ui.col(kids)  (kids: List[ui.Node[Msg]])   layout only
ui.list(items)  ui.item(key,kids)        keyed rows (key: Str, unique in the list)
ui.enabled(cond,widget)                  a disabled widget cannot be pressed
ui.app(init,update,view)                 update returns the model
ui.app_cmd(init,first_cmd,update,view)   update returns (model,ui.Cmd[Msg]); ui.no_cmd(), ui.fetch(url,|r|Msg.Got(r)) with r: Res[Str,Str]
ui.with_ticks(app,|m| some((ms,msg)) or none)   while some, `msg` arrives every `ms` milliseconds
```

- `view` must not depend on anything but the model. All changes are arms of the one `match` in `update`.
- An event passes its value in the message: a field is a variant (`Name(Str)`) and an arm. Enum variants are not functions: write `|s|Msg.Name(s)`; variants are qualified in expressions (`Msg.Greet`) and bare in `match` arms.
- Labels are what the user and the tests see and press: exact, and unique on a screen.
- `update` builds a new model (`Model{..}`) or copies and edits (`var n=m` ... `n`); `xs.remove(i)` returns the removed value: `let _=xs.remove(i)`.
- A function that builds part of the tree returns `ui.Node[Msg]`; list items come from `xs.enumerate().map(..)`. Navigation is a value in the model that `view` matches on.
