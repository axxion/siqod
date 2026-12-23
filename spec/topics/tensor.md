# Topic: tensor

`use std.tensor`: deterministic CPU n-dimensional tensors (`Tensor[T]`) in pure Siqod for reference AI inference and hardware golden models. Row-major (C-order) storage, zero-copy strided views, right-aligned broadcasting, axis reductions, `dot`, 2-D and batched `matmul`, a bit-exact `F32x4` SIMD `F32` matmul micro-kernel, general `einsum`, and `std.fp` (`Fp16`/`Bf16`) conversions.

```siqod run
use std.tensor

let a = tensor.from_list([1, 2, 3, 4, 5, 6], [2, 3]).unwrap()
let b = tensor.from_list([7, 8, 9, 10, 11, 12], [3, 2]).unwrap()
let c = a.matmul(b).unwrap()
print(c.shape())
print(c.to_list())
print(tensor.einsum("ij,jk->ik", [a, b]).unwrap() == c)
```

```output
[2, 2]
[58, 64, 139, 154]
true
```

## Dtypes (`trait Scalar`)

Implemented for `F32`, `Float` (F64), `I32`, and `Int` (I64). Half-precision formats convert to and from `Tensor[F32]` via `std.fp`:

```
tensor.from_fp16(xs, shape)->Res[Tensor[F32], Err]    tensor.to_fp16(t)->List[fp.Fp16]    tensor.from_fp16_tensor(t)->Tensor[F32]
tensor.from_bf16(xs, shape)->Res[Tensor[F32], Err]    tensor.to_bf16(t)->List[fp.Bf16]    tensor.from_bf16_tensor(t)->Tensor[F32]
```

## Creation

```
tensor.zeros[T](shape)   tensor.ones[T](shape)   tensor.full(shape, v)   tensor.scalar(v)
tensor.from_list(data, shape)   tensor.from_1d(data)
tensor.arange[T](start, stop, step)   tensor.eye[T](n)   tensor.eye_rect[T](rows, cols)
```

`zeros`, `ones`, `full`, `from_list`, `arange`, `eye` and `eye_rect` return `Res[Tensor[T], tensor.Err]`; `scalar` and `from_1d` return the tensor (no panics on negative dimensions, length mismatch, size overflow, or `step == 0`).

## Metadata, indexing, and zero-copy views

```
meta     shape() strides() offset() ndim() numel() is_empty() is_contiguous() raw_data()
read     get(idx)->Res[T, Err]   item()->Res[T, Err]   to_list()->List[T]   contiguous()->Tensor[T]
views    view(shape)  reshape(shape)  transpose(a0, a1)  t()  permute(axes)
         squeeze(axis: Opt[Int])  unsqueeze(axis)  broadcast_to(shape)
         slice(specs: List[SliceSpec])  slice_axis(axis, start, stop, step)  select(axis, index)
```

- Every operation of the `views` row returns `Res[Tensor[T], tensor.Err]` (`a.t()?.matmul(b)?`); `contiguous()` returns the tensor.
- `SliceSpec`: `SliceSpec.all()`, `SliceSpec.range(start, stop)`, `SliceSpec.stepped(start, stop, step)`.
- `view` requires contiguity (`NonContiguousReshape` otherwise); `reshape` is zero-copy when contiguous and copies otherwise, and supports one `-1` inferred dimension (a product of dimensions that overflows `Int` is `SizeOverflow`). `arange` never overflows and refuses more than 2^31 elements (`SizeOverflow`).
- `transpose`, `t`, `permute`, `squeeze`, `unsqueeze`, `slice`, `slice_axis`, `select`, and `broadcast_to` (stride 0) share the underlying `data` without copying.
- `offset`, `ndim`, `numel`, `is_empty`, `is_contiguous`, `get`, and `item` are `!noalloc!nopanic`.

## Elementwise operations and reductions

```
elem     a.add(b)  a.sub(b)  a.mul(b)  a.div(b)  a.neg()  a.scale(s)  a.add_scalar(s)
         a.map(|x| ...)  a.zip_map(b, |x, y| ...)
reduce   sum_all()  prod_all()  min_all()->Res  max_all()->Res  mean_all()->Res[Float, Err]  argmax_all()->Res[Int, Err]
axis     sum_axis(ax, keepdim)  prod_axis(ax, keepdim)  min_axis(ax, keepdim)  max_axis(ax, keepdim)
         mean_axis(ax, keepdim)  argmax_axis(ax, keepdim)
```

- Returns: `add`, `sub`, `mul`, `div`, `zip_map` and every `_axis` reduction give `Res[Tensor, tensor.Err]`; `neg`, `scale`, `add_scalar`, `map` the tensor; `sum_all`, `prod_all` the scalar `T`.
- Binary elementwise ops apply right-aligned broadcasting (`tensor.broadcast_shape(a, b)->Res[List[Int], tensor.Err]`).
- Integer `div` returns `DivisionByZero` or `IntegerOverflow` (`min_value / -1`) instead of trapping.
- `min_*`, `max_*`, `mean_*`, and `argmax_*` return `EmptyReduction` on zero-sized inputs; `argmax_*` returns the first index achieving the maximum.

## Linear algebra and `einsum`

```
a.dot(b)->Res[T, Err]
a.matmul(b)->Res[Tensor[T], Err]
tensor.matmul_f32_simd(a, b)->Res[Tensor[F32], Err]
tensor.einsum(spec: Str, operands: List[Tensor[T]])->Res[Tensor[T], Err]
```

- `matmul` handles `1D x 1D` (scalar), `2D x 2D`, `2D x 1D`, `1D x 2D`, and batched `N-D x M-D` with broadcasted leading batch dimensions.
- `matmul_f32_simd` packs `Buf[F32]` panels and runs a 4x4 `F32x4` micro-kernel; every output bit matches `Tensor[F32].matmul`.
- `einsum` supports explicit (`"ij,jk->ik"`, `"bij,bjk->bik"`, `"ii->i"`, `"ii->"`, `"ij->ji"`, `"i,i->"`, `"i,j->ij"`, `"ab,bc,cd->ad"`) and implicit (`"ij,jk"`, `"i,i"`) subscripts for any number of operands.

## Determinism contract

Every floating-point operation uses Siqod's IEEE 754 `+ - * /` with no fused multiply-add and no reassociation:
- Full reductions fold in row-major index order; axis reductions fold over `0..shape[axis]` from `0` (sum) or `1` (prod).
- `dot` and `matmul` (including `matmul_f32_simd`) fold `acc = acc + a[..., q] * b[q, ...]` for `q = 0..k` from `0`.
- `einsum` orders contracted labels by first left-to-right appearance in `spec` and folds their index tuples in row-major lexicographical order from `0`, multiplying operands left to right.
