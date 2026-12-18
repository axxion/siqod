# Topic: agent

The agent port of `std.ui`: what a model that drives a window through the tree sees and may do, and what it can never learn or fake. `Ui.act` and `Ui.dump_agent` are the older, simpler forms; this sheet is the rest. The agent is untrusted: it can be steered by text on the screen.

```siqod run
use std.ui
use std.ui_node
use std.ui_widgets
var pw=""
let u=ui.Ui.new(320,200)
u.begin()
with u.pad(16).col(){
u.secret("Password",mut pw)
u.danger("Delete all")
}
u.finish()
let before=u.agent_snapshot(true)
let h=u.handle(u.find("Delete all").unwrap().id).unwrap()
print(u.act_h(h,ui_node.A_ACTIVATE,0,"",ui_node.AGENT).is_ok())
u.tap("Password")
u.begin()
with u.pad(16).col(){
u.secret("Password",mut pw)
u.danger("Remove all")
}
u.finish()
print(u.act_h(h,ui_node.A_ACTIVATE,0,"",ui_node.AGENT).show())
let d=ui.Ui.agent_diff(before,u.agent_snapshot(true))
print("{d.deletes.len()} deleted, {d.upserts.len()} upserted")
print(u.agent_view(true))
```

```output
true
err(Stale)
1 deleted, 2 upserted
window "" #hox80n g2
  group "" #5z2woi g2
    textbox "Password" = "<secret>" [focused secret] #42ylne g2
    button "Remove all" [destructive] #4pm8c0 g3
```

- Handle: `Ui.handle(id)` gives `ui_node.Handle{id,epoch,gen,hash,sub}`. `gen` grows when the node's role, name, shown text, state bits (not the pointer, not the focus ring), allowed actions or surroundings change. `hash` is 32 hex digits of SHA-256 over role, shown text, accessible name, allowed-action mask and effect class (`ui_node.shash`; the same on every target; a secret's value is not in it). A node that is gone, or whose `gen` or `hash` differ, is `Stale`.
- Acting: `Ui.act_h(h,action,n,s,origin)` and `act_at_h` refuse `Stale` for every action when the handle no longer matches, whatever the tree's epoch. `Ui.act_strict` also refuses when anything in the node's subtree (geometry included) changed: for what is hard to undo. A tolerance by risk class is the confirmation's to add. The older `Ui.act(snapshot,...)` is unchanged. A tree action never reports hardware: origin `HARDWARE` is reported as `AGENT`.
- Names and text: a `View` and an `AgentNode` have `name` (accessible name) and `text` (what is shown) apart; the agent dump prints `text "..."` after the name when they differ. The name of a node may be longer than its text, differ in case, punctuation and the toolkit's own words (`options`, `header`); if neither contains the other (`ui_node.contradicts`) it is a lie to the reader.
- Untrusted visual: the toolkit sets `ui_node.UNTRUSTED_VISUAL` (state `untrusted_visual_mismatch`) on a node with actions or a name that is off the surface, has no area, shows at under 90 percent opacity (`Ui.opacity(p)`: declared by whoever fades a node; the painter does not apply it) or whose name contradicts its text. `siq ui check` reports U0305 (contradiction) and U0306 (the rest) as errors. `Ui.agent_view(hide)` and `dump_agent` (hide on) leave them out and say how many; `dump` keeps them. An agent's action on one is `Untrusted`.
- Secret: in an agent snapshot a secret node has the value `<secret>`, no hint, no `invalid` state, and its box and its parent's rounded out to a 32 px grid; typing moves no epoch, generation, hash or diff (6 and 18 characters give the same bytes).
- Snapshot and diff: `Ui.agent_snapshot(hide)` is `ui_node.AgentSnap{epoch,focus,nodes,truncated,hidden}` in tree order (each node: id, parent, `after` (previous sibling), gen, hash, role, name, text, value, hint, flags, box), at most `ui_node.AGENT_MAX_NODES` nodes (more: `truncated` and a problem). `Ui.agent_diff(prev,now)` is `AgentDiff{from_epoch,to_epoch,upserts,deletes,focus}`, canonical (`text()`); `ui_node.agent_apply(snap,diff)` applying the diffs in order gives the last snapshot. Coalescing (50 ms windows) is the host's.
- Activation: `button_ex`, `primary_ex`, `danger_ex`, `ghost_ex` return `ui_node.Activation{hit,origin,src,key,phase,mods,id}` (`origin` `HARDWARE`, `SYNTHETIC`, `AGENT`; `src` `SRC_POINTER`, `SRC_KEY`, `SRC_TREE`; `phase` `PH_UP` of a pointer, `PH_DOWN` of a key); `Ui.activation()` is the last of the frame. The `Bool` widgets are unchanged.
- Confirmation: `confirm_safe()` before a button: Enter, NumpadEnter and Space never activate it; a click does; `confirm_key("KeyY")` names the one key that does. A dialog's initial focus skips it (or goes to the `safe()` one). `Ui.set_opaque(true)` draws the surface with no translucent scrim, no shadow and no motion; `siq ui check` U0307 fails a confirmation surface that is not opaque.
- Not here: risk classes R0 to R4, the signed grant, the log, the display server's side (the strip, the kill epoch), CaMeL-style planning: `docs/ui-design.md` "The agent port".
