# Topic: gltf

`std.gltf`: glTF 2.0 models, what AI mesh and auto-rigging tools write: `.glb` (binary) and `.gltf` (JSON, buffers in `data:` URIs or files beside it). `gltf.load(path)` (`!fs`) reads a file and the files it names; `gltf.parse(bytes)` (pure) reads the bytes of a file that holds everything. The result is a `gltf.Doc`: meshes, materials with their base colour image, nodes, skins, animations, and conversions to `std.anim` (`siq topic anim`) and `std.surf` (`siq topic surf`).

```siqod
use std.gltf

fn skin_count(path: Str) -> Res[Int, gltf.Err]!fs {
    let doc = gltf.load(path)?
    ok(doc.skins.len())
}
```

A skinned model as a skeleton, a clip, a posed mesh and a drawing (the bar has two bones; `'` stands for `"` in the JSON to keep it short):

```siqod run
use std.gltf
use std.anim
use std.surf
// A skinned bar of three segments: bones Root and Tip (1 up), a rotation of the root over 1 s. Quotes are written as ' to keep the text short.
const MODEL:Str="\{'asset':\{'version':'2.0'},'buffers':[\{'byteLength':372,'uri':'data:application/octet-stream;base64,AACAvgAAAAAAAAAAAACAPgAAAAAAAAAAAACAvgAAgD8AAAAAAACAPgAAgD8AAAAAAACAvgAAAEAAAAAAAACAPgAAAEAAAAAAAQAAAAEAAAABAAAAAQAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAAA/AAAAPwAAAAAAAAAAAAAAPwAAAD8AAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAECAQMCAgMEAwUEAACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPwAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAIC/AAAAAAAAgD8AAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAD/Xs10/'}],'bufferViews':[\{'buffer':0,'byteLength':372}],'accessors':[\{'bufferView':0,'componentType':5126,'count':6,'type':'VEC3'},\{'bufferView':0,'byteOffset':72,'componentType':5121,'count':6,'type':'VEC4'},\{'bufferView':0,'byteOffset':96,'componentType':5126,'count':6,'type':'VEC4'},\{'bufferView':0,'byteOffset':192,'componentType':5121,'count':12,'type':'SCALAR'},\{'bufferView':0,'byteOffset':204,'componentType':5126,'count':2,'type':'MAT4'},\{'bufferView':0,'byteOffset':332,'componentType':5126,'count':2,'type':'SCALAR'},\{'bufferView':0,'byteOffset':340,'componentType':5126,'count':2,'type':'VEC4'}],'meshes':[\{'primitives':[\{'attributes':\{'POSITION':0,'JOINTS_0':1,'WEIGHTS_0':2},'indices':3}]}],'nodes':[\{'name':'Bar','mesh':0,'skin':0},\{'name':'Root','children':[2]},\{'name':'Tip','translation':[0,1,0]}],'skins':[\{'joints':[1,2],'inverseBindMatrices':4}],'animations':[\{'name':'bow','samplers':[\{'input':5,'output':6}],'channels':[\{'sampler':0,'target':\{'node':1,'path':'rotation'}}]}],'scenes':[\{'nodes':[0,1]}]}"
fn draw(m:surf.Mesh){
let w=37
let h=12
var cells:List[Str]=[]
for _i in 0..w*h{
cells.push(".")
}
for t in 0..m.tris.len()/3{
for e in 0..3{
let a=m.tris[t*3+e]
let b=m.tris[t*3+(e+1)%3]
for s in 0..=24{
let u=s.to[Float]()/24.0
let x=m.data[a*20]*(1.0-u)+m.data[b*20]*u
let y=m.data[a*20+1]*(1.0-u)+m.data[b*20+1]*u
let cx=((x+2.2)/4.4*(w-1).to[Float]()+0.5).floor().to[Int]()
let cy=(y/2.2*(h-1).to[Float]()+0.5).floor().to[Int]()
if cx>=0 and cx<w and cy>=0 and cy<h{
cells.set((h-1-cy)*w+cx,"#")
}
}
}
}
for r in 0..h{
print(cells[r*w..r*w+w].join(""))
}
}
fn main(){
let doc=gltf.parse(MODEL.replace("'","\"").to_bytes()).unwrap()
let rig=gltf.rig(doc,0).unwrap()
let clip=gltf.clips(doc,rig,true)[0]
let mesh=gltf.surf_mesh(doc,0,0.1).unwrap()
let bind=gltf.binding(doc,0,rig).unwrap()
print("{doc.meshes[0].prims[0].count} vertices, {rig.skeleton.len()} bones, clip `{clip.name}` {clip.length} s")
for t in [0.0,1.0]{
let mats=anim.skin_mats(rig.skeleton,anim.fk(rig.skeleton,clip.sample_at(rig.skeleton,t)))
print("t = {t}")
draw(anim.skin_mesh(mesh,bind,mats))
}
}
```

```output
6 vertices, 2 bones, clip `bow` 1.0 s
t = 0.0
.....................................
................#####................
................##..#................
................###.#................
................#.###................
................#..##................
................#####................
................##..#................
................###.#................
................#.###................
................#..##................
................#####................
t = 1.0
.....................................
.....................................
.....................................
.....................................
.....................................
....###..............................
...##..###...........................
...##########........................
....####...#####.....................
.......#####...####..................
..........##########.................
.............###..#..................
```

```
doc       gltf.parse(bytes) / gltf.load(path) -> Res[gltf.Doc, gltf.Err]   gltf.parse_files(bytes, [(name, bytes)])   gltf.externals(bytes) -> Res[List[Str], gltf.Err] (the files a model names)
Doc       meshes (name, prims)  materials  images  nodes  skins  animations  scenes  scene (-1: none)  world (4x4 by columns per node)  order (parents first)  generator   doc.find_node(name) doc.find_animation(name) -> Int (-1)
Prim      count  positions (Buf[F32], 3 a vertex)  normals (3)  uvs (TEXCOORD_0, 2)  joints (Buf[U16], 4)  weights (Buf[F32], 4)  indices (Buf[U32], triangles)  material (-1)   absent attributes are empty
Material  name  color [r,g,b,a]  texture (index of doc.images, -1)  tex_coord  metallic  roughness  alpha_mode  alpha_cutoff  double_sided
Image     name  mime  bytes (the file)  decoded  width  height  rgba (Buf[U8])   the base colour images that are PNG or JPEG are decoded to RGBA, any other format stays raw bytes
Node      name  parent (-1)  children  mesh (-1)  skin (-1)  t (Vec3)  r (Quat)  s (Vec3)  local (matrix)      Skin: name  joints (nodes)  ibm (16 per joint)  skeleton
Animation name  length  channels: Channel { node, path (gltf.TRANSLATION ROTATION SCALE WEIGHTS), interp (gltf.STEP LINEAR CUBIC), times, values }  (CUBIC: in-tangent, value, out-tangent per key)
anim      gltf.rig(doc, skin) -> Res[gltf.Rig, Err]: Rig { skeleton (anim.Skeleton, parents first), nodes (node of each bone), bone_of_joint (bone of each joint index of JOINTS_0), skin }
          gltf.clips(doc, rig, looped) -> List[anim.Clip] (translation and rotation of the joints; STEP, LINEAR, and CUBICSPLINE sampled into 4 linear keys a segment; scale and weights left out)
surf      gltf.surf_mesh(doc, node, cell) -> Res[surf.Mesh, Err] (all primitives of the node's mesh, positions and normals, at rest; a skinned mesh as the joints and inverse bind matrices carry it, else by the node's world matrix)
          gltf.binding(doc, node, rig) -> Res[anim.Binding, Err] (the joints and weights as bones; weights made to sum to 1), then anim.skin_mesh(mesh, binding, anim.skin_mats(sk, anim.fk(sk, pose)))
err       Bad(why)  Truncated  Unsupported(what)  Limit(which)  Missing(file)  Io(why)      e.text() -> Str (one line)
```

- Read: positions, normals, TEXCOORD_0, JOINTS_0 and WEIGHTS_0, indices; all component types (byte, short, int, float) with `normalized`, strides, byte offsets, sparse accessors, accessors without a view (zeros), `KHR_mesh_quantization`; triangles, strips and fans (turned into lists); the base colour factor and texture, metallic, roughness, alpha mode; node `matrix` or TRS (a matrix is split into t, r, s); skins; translation, rotation, scale and weights channels with STEP, LINEAR and CUBICSPLINE.
- `std.anim` has rigid transforms and no scale: a bone's offset is in world units (the scale of nodes above the joints, such as an armature, is folded into the offsets and the keys), the scale of a joint node and scale channels are dropped, and rotations blend by normalized lerp. Bones are in the order of the node tree, not of the skin's list: use `bone_of_joint`. The rest pose is the file's vertices, and a pose equals glTF's skinning for rigid joints, a uniform scale and inverse bind matrices that match the rest pose.
- Not read: morph targets, cameras, lights, other textures than the base colour (and `KHR_texture_transform`); points and lines, Draco, Meshopt, BasisU and any other required extension are `Unsupported`.
- The file is not trusted: every length, offset, count, stride, index and bound is checked, and a wrong file is a `gltf.Err`, never a trap. Limits: 256 MiB of files, 32 MiB of JSON, 16.7 million elements in an accessor, 67 million numbers and 67 million image pixels in all, 262,144 nodes nested 4,096 deep, 65,535 joints in a skin. Key times must increase, floats be finite, nodes have one parent and no cycle; a joint index beyond the skin is an error where the mesh is used.
- File names: a URI is a plain relative path below the directory of the model (`%XX` decoded): no scheme, drive, `\`, absolute path, `..`, empty segment, control byte or device name; nothing is fetched from a network. Symbolic links in the directory are followed. `parse` of a model that names files is `Missing(name)`; `parse_files` takes them.
