# Topic: ui (frame loop)

The program is a loop: `ui.frame()` shows what the last turn described, waits for input and returns `true` until the app ends. A widget is a call that adds to this turn's tree and returns what the user did to it. State is plain variables; an input edits one through `mut`.

```siqod
use pkg.ui as gui
var ui=gui.start()
var name=""
var greeting=""
while ui.frame(){
ui.input("Name",mut name)
if ui.enabled(name!="").button("Greet"){greeting="Hello, {name}"}
if greeting!=""{ui.text(greeting)}
}
```

```
ui.text(s)                         ui.image(alt)           ui.spacer()
ui.button(label)->Bool             true in the turn it was pressed
ui.check(label,mut b:Bool)->Bool   toggle        ui.input(label,mut s:Str)->Bool   text field
ui.stepper(label,mut n:Int,lo,hi)->Bool          ui.back(title)->Bool   back control of a screen
with ui.row(){..}  with ui.col(){..}             layout only
with ui.list(){ with ui.item(key){..} }          keyed rows (key: Str, unique in the list)
ui.enabled(cond).button("Save")    a style comes before its widget; a disabled widget cannot be pressed
ui.fetch(url,attempt)->Opt[Res[Str,Str]]   none while loading, then some(ok(text)) or some(err(msg));
                                   a larger `attempt` is a new request (Retry); the answer lives as long as it is asked for
ui.dt()->Int                       milliseconds that passed in a time event, else 0
```

- The body runs twice per input: once with the event (the widget returns `true`), then again to show the result. Change state only in event branches (`if ui.button(..){..}`, `if ui.input(..){..}`) or from `ui.dt()`; anything else runs on both turns. Time: `if running{ms+=ui.dt()}` is right (it is 0 in the second turn); reading a clock or adding a constant per turn is not.
- Labels are what the user and the tests see and press: exact, and unique on a screen. An input's text is the value the variable holds.
- `mut` takes a variable, a field of one, or an element of a list: `ui.check("Done",mut xs[i].done)`.
- Do not remove from a list while drawing it: remember the index (`gone=i`) and remove after the loop.
- A function that draws takes the context: `fn row(ui:gui.Ui,t:Todo)`; a `pub` one also declares `!ui` (a private one has it inferred). Navigation is a variable matched in the body; `ui.back(title)` is the back control.
