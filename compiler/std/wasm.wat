;; The runtime of `--target wasm`, in a subset of the WebAssembly text format that both compilers
;; assemble (`compiler/src/wasm.rs`, `selfhost/src/wasm.sq`): the module's imports from WASI preview 1,
;; output, traps, the allocator, and the helpers of strings and lists that the native runtime
;; (`runtime.rs`) has in machine code, with the same semantics and messages.
;;
;; The subset: `(import "module" "name" (func $id (param i32 ...) (result i32)))`, then functions
;; `(func $id (param $name type) ... (result type) (local $name type) ... instructions)`. Instructions
;; are written flat, one or more per line: `block`, `loop` and `if` take an optional `$label` and an
;; optional `(result type)` and close with `end`; `br`, `br_if` name a label; memory accesses take an
;; optional `offset=N`; `str "text"` pushes the address (an i64) of a static string object, laid out
;; like every string: `[rc = -1 | length | bytes]`. Values the generated code passes are i64 (integers,
;; booleans, characters, addresses) or f64; addresses inside are i32.
;;
;; Memory: 0-511 the runtime's words and scratch space, 512-2559 the parts of a `concat`, then the memo
;; tables of the program, its static data, and the heap, which grows with `memory.grow`.
;;   8 live blocks (i64)      16 free lists of the 13 size classes (16 to 65536 bytes, i32 each in 8)
;;   120 chunk pointer        128 chunk end            136 free large blocks (i32)      140 1 while `try_alloc` runs (i32)
;;   144 the scheduler's word (`task.sys_global`)      152 the element `list_set` replaced
;;   160 iovec  168 count  176, 180 sizes  184 a clock  200-232 digits  256 a poll subscription
;;   320 its event  352 the number of events  416-471 what replaces the effects of fs, net, time, io (word 4), rand (word 6: 464)
;; A block is `[size class, or 99 for a large block | next free block, or the size of a large block |
;; the object]`; a free large block keeps the next one at +16.

(import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "fd_read" (func $fd_read (param i32 i32 i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "proc_exit" (func $proc_exit (param i32)))
(import "wasi_snapshot_preview1" "args_sizes_get" (func $args_sizes_get (param i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "args_get" (func $args_get (param i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "environ_sizes_get" (func $environ_sizes_get (param i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "environ_get" (func $environ_get (param i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "clock_time_get" (func $clock_time_get (param i32 i64 i32) (result i32)))
(import "wasi_snapshot_preview1" "poll_oneoff" (func $poll_oneoff (param i32 i32 i32 i32) (result i32)))
(import "wasi_snapshot_preview1" "random_get" (func $random_get (param i32 i32) (result i32)))

;; A short wait before a write or a read is tried again (a spin on the monotonic clock: 0.1 ms; `poll_oneoff` is no help here, node's `wasi` has been seen to
;; never come back from it).
(func $backoff
  (local $end i64)
  call $monotonic i64.const 100000 i64.add local.set $end ;;@plain
;;@sim i32.const 1 call $clock i64.const 100000 i64.add local.set $end
  block $done
    loop $spin
      call $monotonic local.get $end i64.ge_s br_if $done ;;@plain
;;@sim i32.const 1 call $clock local.get $end i64.ge_s br_if $done
      br $spin
    end
  end
)

;; Write `n` bytes from `p` to the file descriptor `fd`, all of them: a short write goes on with the rest, and a pipe that is full
;; (EAGAIN, errno 6, nothing written: a non-blocking pipe whose reader is slower than the program) is waited for a moment and written again;
;; any other failure gives up.
(func $write_bytes (param $fd i32) (param $p i32) (param $n i32)
  (local $done i32) (local $err i32)
  block $out
    loop $again
      local.get $n
      i32.eqz
      br_if $out
      i32.const 160 local.get $p i32.store
      i32.const 164 local.get $n i32.store
      i32.const 168 i32.const 0 i32.store
      local.get $fd i32.const 160 i32.const 1 i32.const 168 call $fd_write local.set $err
      local.get $err
      if
        local.get $err i32.const 6 i32.ne br_if $out
        call $backoff
        br $again
      end
      i32.const 168 i32.load local.set $done
      local.get $done i32.eqz br_if $out
      local.get $p local.get $done i32.add local.set $p
      local.get $n local.get $done i32.sub local.set $n
      br $again
    end
  end
)

;; The bytes of the string object `s`.
(func $write_str (param $fd i32) (param $s i64)
  local.get $fd
  local.get $s i32.wrap_i64 i32.const 16 i32.add
  local.get $s i32.wrap_i64 i64.load offset=8 i32.wrap_i64
  call $write_bytes
)

(func $print (param $s i64)
;;@sim local.get $s i64.const 7965430567568776329 call $sim_note_print
  i32.const 1 local.get $s call $write_str
  i32.const 1 str "\n" call $write_str
)

(func $eprint (param $s i64)
;;@sim local.get $s i64.const 4336154898569367705 call $sim_note_print
  i32.const 2 local.get $s call $write_str
  i32.const 2 str "\n" call $write_str
)

;; `io.write`: the text on standard output, no newline.
(func $write (param $s i64)
;;@sim local.get $s i64.const -934360513171309703 call $sim_note_print
  i32.const 1 local.get $s call $write_str
)

;; `proc.exit`: the program ends with the status.
(func $exit (param $code i64)
;;@sim call $sim_report
  local.get $code i32.wrap_i64 call $proc_exit
)

;; `io.sys_read_bytes`: `(count, bytes)` of up to `max` bytes of standard input (0 at the end, and when reading fails; a pipe with nothing yet, EAGAIN, is waited for).
(func $stdin (param $max i64) (result i64)
  (local $s i64) (local $n i32) (local $err i32)
  local.get $max i64.const 16 i64.add call $alloc_obj local.set $s
  i32.const 160 local.get $s i32.wrap_i64 i32.const 16 i32.add i32.store
  i32.const 164 local.get $max i32.wrap_i64 i32.store
  i32.const 168 i32.const 0 i32.store
  block $got
    loop $retry
      i32.const 168 i32.const 0 i32.store
      i32.const 0 i32.const 160 i32.const 1 i32.const 168 call $fd_read local.set $err
      local.get $err i32.eqz br_if $got
      local.get $err i32.const 6 i32.ne
      if
        i32.const 168 i32.const 0 i32.store
        br $got
      end
      call $backoff
      br $retry
    end
  end
  i32.const 168 i32.load local.set $n
  local.get $s i32.wrap_i64 local.get $n i64.extend_i32_u i64.store offset=8
  local.get $n i64.extend_i32_u local.get $s call $pair
)

;; `error: message` on standard error, then the exit status `code`.
(func $trap_code (param $msg i64) (param $code i64)
  i32.const 2 str "error: " call $write_str
  i32.const 2 local.get $msg call $write_str
  i32.const 2 str "\n" call $write_str
;;@sim call $sim_report
  local.get $code i32.wrap_i64 call $proc_exit
  unreachable
)

(func $trap (param $msg i64)
  local.get $msg i64.const 101 call $trap_code
)

;; A trap that names values: `tpl` (a string) copied to a new string with `%1` `%2` `%3` replaced by the values
;; as signed numbers and `%a` `%b` `%c` as unsigned ones (the native runtime's `trap_fmt`, the interpreter's words).
(func $trap_fmt (param $tpl i64) (param $a i64) (param $b i64) (param $c i64)
  (local $t i32) (local $n i32) (local $i i32) (local $ch i32) (local $k i32) (local $o i32) (local $p i32)
  (local $neg i32) (local $u i32) (local $x i64) (local $out i64)
  local.get $tpl i32.wrap_i64 local.set $t
  local.get $t i64.load offset=8 i32.wrap_i64 local.set $n
  ;; 9.895: the report of a trap needs no memory: without any the message is written where the parts of a `concat` are.
  local.get $n i64.extend_i32_u i64.const 96 i64.add call $try_alloc local.tee $out
  i64.eqz
  if
    i64.const 512 local.set $out
  end
  local.get $out i32.wrap_i64 i64.const 1 i64.store
  local.get $out i32.wrap_i64 i32.const 16 i32.add local.set $o
  block $done
    loop $top
      local.get $i local.get $n i32.ge_u br_if $done
      local.get $t local.get $i i32.add i32.load8_u offset=16 local.set $ch
      local.get $i i32.const 1 i32.add local.set $i
      local.get $ch i32.const 37 i32.eq
      local.get $i local.get $n i32.lt_u
      i32.and
      if
        local.get $t local.get $i i32.add i32.load8_u offset=16 local.set $k
        local.get $i i32.const 1 i32.add local.set $i
        local.get $k i32.const 97 i32.ge_u local.set $u
        local.get $k i32.const 97 i32.const 49 local.get $u select i32.sub local.set $k
        local.get $b local.get $a local.get $k i32.const 1 i32.eq select local.set $x
        local.get $c local.get $x local.get $k i32.const 2 i32.eq select local.set $x
        local.get $u i32.eqz local.get $x i64.const 0 i64.lt_s i32.and local.tee $neg
        if
          i64.const 0 local.get $x i64.sub local.set $x
        end
        i32.const 232 local.set $p
        loop $digit
          local.get $p i32.const 1 i32.sub local.tee $p
          local.get $x i64.const 10 i64.rem_u i64.const 48 i64.add i64.store8
          local.get $x i64.const 10 i64.div_u local.tee $x
          i64.const 0 i64.ne br_if $digit
        end
        local.get $neg
        if
          local.get $p i32.const 1 i32.sub local.tee $p
          i32.const 45 i32.store8
        end
        local.get $o local.get $p i32.const 232 local.get $p i32.sub call $copy
        local.get $o i32.const 232 local.get $p i32.sub i32.add local.set $o
      else
        local.get $o local.get $ch i32.store8
        local.get $o i32.const 1 i32.add local.set $o
      end
      br $top
    end
  end
  local.get $out i32.wrap_i64 local.get $o local.get $out i32.wrap_i64 i32.const 16 i32.add i32.sub i64.extend_i32_u i64.store offset=8
  local.get $out call $trap
)

;; `bytes` (a multiple of 64 KiB) more memory: the address of the first new byte (0 for `try_alloc` when there is none).
(func $grow (param $bytes i32) (result i32)
  (local $old i32)
  local.get $bytes i32.const 16 i32.shr_u
  memory.grow
  local.tee $old
  i32.const -1 i32.eq
  if
    i32.const 140 i32.load i32.eqz
    if
      str "out of memory" call $trap
    end
    i32.const 0
    return
  end
  local.get $old i32.const 16 i32.shl
)

;; New room for small blocks, up to the chunk end it sets: 1 MiB of new memory, else of a freed large block (the whole of it when it is no larger), else the
;; largest free small block of `cs` bytes or more, else 64 KiB (0 for `try_alloc` when there is none).
(func $chunk (param $cs i32) (result i32)
  (local $b i32) (local $n i32) (local $slot i32)
  i32.const 16 memory.grow local.tee $b
  i32.const -1 i32.ne
  if
    local.get $b i32.const 16 i32.shl local.set $b
    i32.const 128 local.get $b i32.const 1048576 i32.add i32.store
    local.get $b
    return
  end
  i32.const 136 i32.load local.tee $b
  if
    local.get $b i32.load offset=8 local.tee $n
    i32.const 1048576 i32.gt_u
    if
      local.get $n i32.const 1048576 i32.sub local.set $n
      local.get $b local.get $n i32.store offset=8
      local.get $b local.get $n i32.add local.set $b
      i32.const 1048576 local.set $n
    else
      i32.const 136 local.get $b i32.load offset=16 i32.store
    end
    i32.const 128 local.get $b local.get $n i32.add i32.store
    local.get $b
    return
  end
  i32.const 65536 local.set $n
  i32.const 112 local.set $slot
  loop $class
    local.get $slot i32.load local.tee $b
    if
      local.get $slot local.get $b i32.load offset=8 i32.store
      i32.const 128 local.get $b local.get $n i32.add i32.store
      local.get $b
      return
    end
    local.get $slot i32.const 8 i32.sub local.set $slot
    local.get $n i32.const 1 i32.shr_u local.tee $n
    local.get $cs i32.ge_u br_if $class
  end
  i32.const 65536 call $grow local.tee $b
  if
    i32.const 128 local.get $b i32.const 65536 i32.add i32.store
  end
  local.get $b
)

;; A block of `size` bytes (its header written, not its count).
(func $alloc (param $size i64) (result i64)
  (local $need i32) (local $c i32) (local $cs i32) (local $b i32) (local $slot i32)
  (local $best i32) (local $bestp i32) (local $prev i32) (local $n i32)
  local.get $size i64.const 2147483647 i64.gt_u
  if
    i32.const 140 i32.load i32.eqz
    if
      str "out of memory" call $trap
    end
    i64.const 0
    return
  end
  i32.const 8 i32.const 8 i64.load i64.const 1 i64.add i64.store
  local.get $size i32.wrap_i64 i32.const 16 i32.add local.set $need
  i32.const 0 local.set $c
  i32.const 16 local.set $cs
  block $small
    block $large
      loop $class
        local.get $cs local.get $need i32.ge_u br_if $small
        local.get $cs i32.const 1 i32.shl local.set $cs
        local.get $c i32.const 1 i32.add local.tee $c
        i32.const 13 i32.lt_u br_if $class
      end
    end
    ;; A large block: the best fitting free one, or new memory.
    local.get $need i32.const 65535 i32.add i32.const -65536 i32.and local.set $need
    i32.const 0 local.set $best
    i32.const 136 local.set $prev
    block $searched
      loop $search
        local.get $prev i32.load local.tee $b
        i32.eqz br_if $searched
        local.get $b i32.load offset=8 local.tee $n
        local.get $need i32.ge_u
        if
          local.get $best i32.eqz
          local.get $n local.get $best i32.load offset=8 i32.lt_u
          i32.or
          if
            local.get $b local.set $best
            local.get $prev local.set $bestp
          end
        end
        local.get $b i32.const 16 i32.add local.set $prev
        br $search
      end
    end
    local.get $best
    if
      local.get $bestp local.get $best i32.load offset=16 i32.store
      local.get $best local.set $b
    else
      local.get $need call $grow local.tee $b
      i32.eqz
      if
        i32.const 8 i32.const 8 i64.load i64.const 1 i64.sub i64.store
        i64.const 0
        return
      end
      local.get $b local.get $need i32.store offset=8
    end
    local.get $b i64.const 99 i64.store
    local.get $b i32.const 16 i32.add i64.extend_i32_u
    return
  end
  ;; A small block of class c: the free list, or the current chunk.
  local.get $c i32.const 3 i32.shl i32.const 16 i32.add local.tee $slot
  i32.load local.tee $b
  if
    local.get $slot local.get $b i32.load offset=8 i32.store
  else
    i32.const 120 i32.load local.tee $b
    i32.eqz
    local.get $b local.get $cs i32.add i32.const 128 i32.load i32.gt_u
    i32.or
    if
      ;; The rest of the old chunk is abandoned; small blocks never span chunks.
      local.get $cs call $chunk local.tee $b
      i32.eqz
      if
        i32.const 8 i32.const 8 i64.load i64.const 1 i64.sub i64.store
        i64.const 0
        return
      end
    end
    i32.const 120 local.get $b local.get $cs i32.add i32.store
  end
  local.get $b local.get $c i64.extend_i32_u i64.store
  local.get $b i32.const 16 i32.add i64.extend_i32_u
)

;; `alloc`, or 0 where `alloc` ends the program (9.895).
(func $try_alloc (param $size i64) (result i64)
  i32.const 140 i32.const 1 i32.store
  local.get $size call $alloc
  i32.const 140 i32.const 0 i32.store
)

;;@try (up to the next line like this one: only in a module of a program that uses them, `wasm.without_try`)
;; The routines under `List.try_with_capacity`, `List.try_push` and `List.try_extend` (the native `emit_try_helpers` of `runtime.sq`, which says why). `at`: 4,112 bytes
;; of the module, a word that says whether the 4,096 behind it (from +16) were lent.
;; `ready`: 1 when 16 KiB of small objects can be made without more memory, or the memory for them was there; else 0.
(func $ready (param $at i32) (result i32)
  (local $p i64) (local $b i32)
  i32.const 128 i32.load i32.const 120 i32.load i32.sub i32.const 16384 i32.ge_s
  if
    i32.const 1
    return
  end
  i64.const 65520 call $try_alloc local.tee $p
  i64.eqz
  if
    i32.const 128 i32.load i32.const 120 i32.load i32.sub i32.const 1024 i32.lt_s
    local.get $at i32.load i32.eqz
    i32.and
    if
      local.get $at i32.const 1 i32.store
      i32.const 120 local.get $at i32.const 16 i32.add i32.store
      i32.const 128 local.get $at i32.const 4112 i32.add i32.store
    end
    i32.const 0
    return
  end
  local.get $p call $free
  i32.const 128 i32.load i32.const 120 i32.load i32.sub i32.const 16384 i32.lt_s
  if
    ;; It was a freed block: it becomes the chunk.
    i32.const 112 i32.load local.set $b
    i32.const 112 local.get $b i32.load offset=8 i32.store
    i32.const 120 local.get $b i32.store
    i32.const 128 local.get $b i32.const 65536 i32.add i32.store
  end
  i32.const 1
)

;; A new list of capacity `n` (1 or more), or `nil` (the static empty list) when there is no memory for it.
(func $try_list (param $n i64) (param $nil i64) (param $at i64) (result i64)
  (local $l i64) (local $p i64) (local $a i32)
  local.get $n i64.const 268435456 i64.gt_u
  if
    local.get $nil
    return
  end
  local.get $at i32.wrap_i64 call $ready i32.eqz
  if
    local.get $nil
    return
  end
  local.get $n i64.const 3 i64.shl i64.const 24 i64.add call $try_alloc local.tee $l
  i64.eqz
  if
    local.get $nil
    return
  end
  local.get $l i32.wrap_i64 local.tee $a i64.const 1 i64.store
  local.get $a i64.const 0 i64.store offset=8
  local.get $a local.get $n i64.store offset=16
  i32.const 128 i32.load i32.const 120 i32.load i32.sub i32.const 16384 i32.lt_s
  if
    ;; The room is there after the list too, or the list is not given: its block was the front of what the chunk had, and goes back there.
    i64.const 65520 call $try_alloc local.tee $p
    i64.eqz
    if
      local.get $l call $free
      local.get $a i32.const 16 i32.sub local.tee $a
      i32.load i32.const 3 i32.shl i32.const 16 i32.add
      local.get $a i32.load offset=8 i32.store
      i32.const 120 local.get $a i32.store
      local.get $nil
      return
    end
    local.get $p call $free
    local.get $at i32.wrap_i64 call $ready drop
  end
  local.get $l
)

;; How many elements can be added to `l` without memory: 0 when it has another owner, and, for elements that are objects (`heap`), when no small object can be made.
(func $list_room (param $l i64) (param $heap i64) (param $at i64) (result i64)
  (local $a i32) (local $ok i32)
  local.get $l i32.wrap_i64 local.tee $a
  i64.load i64.const 1 i64.ne
  if
    i64.const 0
    return
  end
  local.get $at i32.wrap_i64 call $ready local.set $ok
  local.get $ok i32.eqz
  local.get $heap i32.wrap_i64
  i32.and
  if
    i64.const 0
    return
  end
  local.get $a i64.load offset=16 local.get $a i64.load offset=8 i64.sub
)
;;@try

;; A new object of `size` bytes with a count of 1.
(func $alloc_obj (param $size i64) (result i64)
  (local $p i64)
  local.get $size call $alloc local.tee $p
  i32.wrap_i64 i64.const 1 i64.store
  local.get $p
)

(func $free (param $p i64)
  (local $b i32) (local $c i32) (local $slot i32)
  local.get $p i32.wrap_i64 i32.const 16 i32.sub local.tee $b
  i64.load i32.wrap_i64 local.set $c
  i32.const 8 i32.const 8 i64.load i64.const 1 i64.sub i64.store
  local.get $c i32.const 99 i32.eq
  if
    local.get $b i32.const 136 i32.load i32.store offset=16
    i32.const 136 local.get $b i32.store
    return
  end
  local.get $c i32.const 3 i32.shl i32.const 16 i32.add local.set $slot
  local.get $b local.get $slot i32.load i32.store offset=8
  local.get $slot local.get $b i32.store
)

;; One more reference (immortal objects keep their negative count).
(func $dup (param $p i64)
  (local $a i32) (local $n i64)
  local.get $p i32.wrap_i64 local.tee $a i64.load local.tee $n
  i64.const 0 i64.ge_s
  if
    local.get $a local.get $n i64.const 1 i64.add i64.store
  end
)

(func $copy (param $dst i32) (param $src i32) (param $n i32)
  block $done
    loop $top
      local.get $n i32.const 8 i32.lt_u br_if $done
      local.get $dst local.get $src i64.load i64.store
      local.get $dst i32.const 8 i32.add local.set $dst
      local.get $src i32.const 8 i32.add local.set $src
      local.get $n i32.const 8 i32.sub local.set $n
      br $top
    end
  end
  block $end
    loop $byte
      local.get $n i32.eqz br_if $end
      local.get $dst local.get $src i32.load8_u i32.store8
      local.get $dst i32.const 1 i32.add local.set $dst
      local.get $src i32.const 1 i32.add local.set $src
      local.get $n i32.const 1 i32.sub local.set $n
      br $byte
    end
  end
)

;; A new string of `n` bytes copied from `src`.
(func $new_str (param $src i32) (param $n i32) (result i64)
  (local $s i64)
  local.get $n i64.extend_i32_u i64.const 16 i64.add call $alloc_obj local.tee $s
  i32.wrap_i64 local.get $n i64.extend_i32_u i64.store offset=8
  local.get $s i32.wrap_i64 i32.const 16 i32.add local.get $src local.get $n call $copy
  local.get $s
)

;; The page's side of an exported function that takes or gives a `Str` or `Bytes` (`@export(host)`): a new object of `n` bytes
;; (`[count 1 | n | bytes]`) whose bytes the page fills at +16, and the page's release of an object it was given or made. Both are
;; exported as `siq_alloc` and `siq_release` when the program has such an export.
(func $host_alloc (param $n i64) (result i64)
  (local $s i64)
  local.get $n i64.const 0 i64.lt_s local.get $n i64.const 2147483000 i64.gt_s i32.or
  if
    unreachable
  end
  local.get $n i64.const 16 i64.add call $alloc_obj local.tee $s
  i32.wrap_i64 local.get $n i64.store offset=8
  local.get $s
)

(func $host_release (param $p i64)
  (local $a i32) (local $n i64)
  local.get $p i32.wrap_i64 local.tee $a i64.load local.tee $n
  i64.const 0 i64.le_s
  if
    return
  end
  local.get $n i64.const 1 i64.eq
  if
    local.get $p call $free
    return
  end
  local.get $a local.get $n i64.const 1 i64.sub i64.store
)

(func $show_int (param $x i64) (param $signed i64) (result i64)
  (local $neg i32) (local $p i32)
  local.get $signed i64.const 0 i64.ne
  local.get $x i64.const 0 i64.lt_s
  i32.and local.tee $neg
  if
    ;; i64::MIN negates to itself, which is the right magnitude when divided unsigned.
    i64.const 0 local.get $x i64.sub local.set $x
  end
  i32.const 232 local.set $p
  loop $digit
    local.get $p i32.const 1 i32.sub local.tee $p
    local.get $x i64.const 10 i64.rem_u i64.const 48 i64.add i64.store8
    local.get $x i64.const 10 i64.div_u local.tee $x
    i64.const 0 i64.ne br_if $digit
  end
  local.get $neg
  if
    local.get $p i32.const 1 i32.sub local.tee $p
    i32.const 45 i32.store8
  end
  local.get $p i32.const 232 local.get $p i32.sub call $new_str
)

;; The UTF-8 encoding of one code point.
(func $show_char (param $c i64) (result i64)
  (local $s i64) (local $a i32) (local $x i32)
  i64.const 20 call $alloc_obj local.tee $s i32.wrap_i64 local.set $a
  local.get $c i32.wrap_i64 local.set $x
  local.get $x i32.const 128 i32.lt_u
  if
    local.get $a local.get $x i32.store8 offset=16
    local.get $a i64.const 1 i64.store offset=8
    local.get $s return
  end
  local.get $x i32.const 2048 i32.lt_u
  if
    local.get $a local.get $x i32.const 6 i32.shr_u i32.const 192 i32.or i32.store8 offset=16
    local.get $a local.get $x i32.const 63 i32.and i32.const 128 i32.or i32.store8 offset=17
    local.get $a i64.const 2 i64.store offset=8
    local.get $s return
  end
  local.get $x i32.const 65536 i32.lt_u
  if
    local.get $a local.get $x i32.const 12 i32.shr_u i32.const 224 i32.or i32.store8 offset=16
    local.get $a local.get $x i32.const 6 i32.shr_u i32.const 63 i32.and i32.const 128 i32.or i32.store8 offset=17
    local.get $a local.get $x i32.const 63 i32.and i32.const 128 i32.or i32.store8 offset=18
    local.get $a i64.const 3 i64.store offset=8
    local.get $s return
  end
  local.get $a local.get $x i32.const 18 i32.shr_u i32.const 240 i32.or i32.store8 offset=16
  local.get $a local.get $x i32.const 12 i32.shr_u i32.const 63 i32.and i32.const 128 i32.or i32.store8 offset=17
  local.get $a local.get $x i32.const 6 i32.shr_u i32.const 63 i32.and i32.const 128 i32.or i32.store8 offset=18
  local.get $a local.get $x i32.const 63 i32.and i32.const 128 i32.or i32.store8 offset=19
  local.get $a i64.const 4 i64.store offset=8
  local.get $s
)

;; Same length and same bytes: 1, else 0.
(func $str_eq (param $x i64) (param $y i64) (result i64)
  (local $a i32) (local $b i32) (local $n i32)
  local.get $x i32.wrap_i64 local.tee $a i64.load offset=8
  local.get $y i32.wrap_i64 local.tee $b i64.load offset=8
  i64.ne
  if
    i64.const 0 return
  end
  local.get $a i32.load offset=8 local.set $n
  local.get $a i32.const 16 i32.add local.set $a
  local.get $b i32.const 16 i32.add local.set $b
  block $tail
    loop $word
      local.get $n i32.const 8 i32.lt_u br_if $tail
      local.get $a i64.load local.get $b i64.load i64.ne
      if
        i64.const 0 return
      end
      local.get $a i32.const 8 i32.add local.set $a
      local.get $b i32.const 8 i32.add local.set $b
      local.get $n i32.const 8 i32.sub local.set $n
      br $word
    end
  end
  block $same
    loop $byte
      local.get $n i32.eqz br_if $same
      local.get $a i32.load8_u local.get $b i32.load8_u i32.ne
      if
        i64.const 0 return
      end
      local.get $a i32.const 1 i32.add local.set $a
      local.get $b i32.const 1 i32.add local.set $b
      local.get $n i32.const 1 i32.sub local.set $n
      br $byte
    end
  end
  i64.const 1
)

;; Bytewise, then by length: 0 less, 1 equal, 2 greater.
(func $str_cmp (param $x i64) (param $y i64) (result i64)
  (local $a i32) (local $b i32) (local $la i32) (local $lb i32) (local $n i32) (local $ca i32) (local $cb i32)
  local.get $x i32.wrap_i64 local.tee $a i32.load offset=8 local.set $la
  local.get $y i32.wrap_i64 local.tee $b i32.load offset=8 local.set $lb
  local.get $la local.get $lb local.get $la local.get $lb i32.lt_u select local.set $n
  local.get $a i32.const 16 i32.add local.set $a
  local.get $b i32.const 16 i32.add local.set $b
  block $tail
    loop $byte
      local.get $n i32.eqz br_if $tail
      local.get $a i32.load8_u local.tee $ca
      local.get $b i32.load8_u local.tee $cb
      i32.ne
      if
        i64.const 0 i64.const 2 local.get $ca local.get $cb i32.lt_u select return
      end
      local.get $a i32.const 1 i32.add local.set $a
      local.get $b i32.const 1 i32.add local.set $b
      local.get $n i32.const 1 i32.sub local.set $n
      br $byte
    end
  end
  local.get $la local.get $lb i32.eq
  if
    i64.const 1 return
  end
  i64.const 0 i64.const 2 local.get $la local.get $lb i32.lt_u select
)

;; One string of the `n` strings whose addresses are at `parts`.
(func $concat (param $parts i32) (param $n i64) (result i64)
  (local $k i32) (local $total i64) (local $s i64) (local $to i32) (local $part i32) (local $len i32)
  ;; 9.629: the total is summed in 64 bits (a list of parts that are one text shared adds up to more than 32 bits); `alloc` refuses what memory cannot hold.
  i64.const 0 local.set $total
  i32.const 0 local.set $k
  block $summed
    loop $sum
      local.get $k i64.extend_i32_u local.get $n i64.ge_u br_if $summed
      local.get $total
      local.get $parts local.get $k i32.const 3 i32.shl i32.add i32.load
      i32.load offset=8 i64.extend_i32_u i64.add local.set $total
      local.get $k i32.const 1 i32.add local.set $k
      br $sum
    end
  end
  local.get $total i64.const 16 i64.add call $alloc_obj local.tee $s
  i32.wrap_i64 local.get $total i64.store offset=8
  local.get $s i32.wrap_i64 i32.const 16 i32.add local.set $to
  i32.const 0 local.set $k
  block $done
    loop $copy
      local.get $k i64.extend_i32_u local.get $n i64.ge_u br_if $done
      local.get $parts local.get $k i32.const 3 i32.shl i32.add i32.load local.tee $part
      i32.load offset=8 local.set $len
      local.get $to local.get $part i32.const 16 i32.add local.get $len call $copy
      local.get $to local.get $len i32.add local.set $to
      local.get $k i32.const 1 i32.add local.set $k
      br $copy
    end
  end
  local.get $s
)

;; `concat` of the parts that consumes the first (`s += x`, 7.28a). When the first part is unique and its block has room (a
;; block is 16 << class bytes with its 16-byte header, or the size kept in the header of a large one) the other parts are
;; copied after it and the length grows; otherwise a new string is made (twice the length of a unique first part when
;; that is what ran out) and the first part is released after the copies.
(func $str_append (param $parts i32) (param $n i64) (result i64)
  (local $k i32) (local $total i64) (local $first i32) (local $len0 i32) (local $size i32) (local $c i32)
  (local $s i64) (local $to i32) (local $part i32) (local $len i32) (local $req i64) (local $unique i32)
  local.get $parts i32.load local.tee $first i32.load offset=8 local.tee $len0 i64.extend_i32_u local.set $total
  i32.const 1 local.set $k
  block $summed
    loop $sum
      local.get $k i64.extend_i32_u local.get $n i64.ge_u br_if $summed
      local.get $total
      local.get $parts local.get $k i32.const 3 i32.shl i32.add i32.load
      i32.load offset=8 i64.extend_i32_u i64.add local.set $total
      local.get $k i32.const 1 i32.add local.set $k
      br $sum
    end
  end
  local.get $first i64.load i64.const 1 i64.eq local.set $unique
  local.get $unique
  if
    local.get $first i32.const 16 i32.sub i32.load local.tee $c
    i32.const 99 i32.eq
    if (result i32)
      local.get $first i32.const 8 i32.sub i32.load
    else
      i32.const 16 local.get $c i32.shl
    end
    local.set $size
    local.get $total i64.const 32 i64.add local.get $size i64.extend_i32_u i64.le_u
    if
      local.get $first local.get $len0 i32.add i32.const 16 i32.add local.set $to
      i32.const 1 local.set $k
      block $done
        loop $copy
          local.get $k i64.extend_i32_u local.get $n i64.ge_u br_if $done
          local.get $parts local.get $k i32.const 3 i32.shl i32.add i32.load local.tee $part
          i32.load offset=8 local.set $len
          local.get $to local.get $part i32.const 16 i32.add local.get $len call $copy
          local.get $to local.get $len i32.add local.set $to
          local.get $k i32.const 1 i32.add local.set $k
          br $copy
        end
      end
      local.get $first local.get $total i64.store offset=8
      local.get $first i64.extend_i32_u
      return
    end
  end
  local.get $total local.set $req
  local.get $unique
  if
    local.get $len0 i64.extend_i32_u i64.const 1 i64.shl local.get $total
    local.get $len0 i64.extend_i32_u i64.const 1 i64.shl local.get $total i64.gt_u
    select local.set $req
  end
  local.get $req i64.const 16 i64.add call $alloc_obj local.tee $s
  i32.wrap_i64 local.get $total i64.store offset=8
  local.get $s i32.wrap_i64 i32.const 16 i32.add local.set $to
  i32.const 0 local.set $k
  block $copied
    loop $again
      local.get $k i64.extend_i32_u local.get $n i64.ge_u br_if $copied
      local.get $parts local.get $k i32.const 3 i32.shl i32.add i32.load local.tee $part
      i32.load offset=8 local.set $len
      local.get $to local.get $part i32.const 16 i32.add local.get $len call $copy
      local.get $to local.get $len i32.add local.set $to
      local.get $k i32.const 1 i32.add local.set $k
      br $again
    end
  end
  local.get $unique
  if
    local.get $first i64.extend_i32_u call $free
  else
    local.get $first i64.load i64.const 0 i64.gt_s
    if
      local.get $first local.get $first i64.load i64.const 1 i64.sub i64.store
    end
  end
  local.get $s
)

;; Code points: every byte that is not a UTF-8 continuation byte, eight at a time while the text has eight more.
(func $str_len (param $s i64) (result i64)
  (local $a i32) (local $end i32) (local $n i64) (local $w i64)
  local.get $s i32.wrap_i64 local.tee $a i32.load offset=8
  local.get $a i32.const 16 i32.add local.tee $a i32.add local.set $end
  i64.const 0 local.set $n
  block $words
    loop $eight
      local.get $end local.get $a i32.sub i32.const 8 i32.lt_u br_if $words
      local.get $n i64.const 8 i64.add
      local.get $a i64.load local.tee $w
      local.get $w i64.const 1 i64.shl i64.const -1 i64.xor i64.and
      i64.const -9187201950435737472 i64.and i64.popcnt
      i64.sub local.set $n
      local.get $a i32.const 8 i32.add local.set $a
      br $eight
    end
  end
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $a i32.load8_u i32.const 192 i32.and i32.const 128 i32.ne
      if
        local.get $n i64.const 1 i64.add local.set $n
      end
      local.get $a i32.const 1 i32.add local.set $a
      br $top
    end
  end
  local.get $n
)

(func $byte_at (param $s i64) (param $i i64) (result i64)
  local.get $i local.get $s i32.wrap_i64 i64.load offset=8 i64.ge_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $s i32.wrap_i64 i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $s i32.wrap_i64 local.get $i i32.wrap_i64 i32.add i64.load8_u offset=16
)

;; The address (before the 16 bytes of the header) of the `n` bytes of `b` from `i` on, which must all be there: the index a trap names is the first that is not.
(func $wide_at (param $b i64) (param $i i64) (param $n i64) (result i32)
  (local $len i64)
  local.get $b i32.wrap_i64 i64.load offset=8 local.set $len
  local.get $i local.get $len i64.ge_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $len i64.const 0 call $trap_fmt
  end
  local.get $i local.get $n i64.add local.get $len i64.gt_u
  if
    str "index %1 out of bounds for length %2" local.get $len local.get $len i64.const 0 call $trap_fmt
  end
  local.get $b i32.wrap_i64 local.get $i i32.wrap_i64 i32.add
)

;; The low 2, 4 or 8 bytes of `x` in reverse order, zeros above them.
(func $swap16 (param $x i64) (result i64)
  local.get $x i64.const 8 i64.shr_u i64.const 255 i64.and
  local.get $x i64.const 255 i64.and i64.const 8 i64.shl
  i64.or
)
(func $swap32 (param $x i64) (result i64)
  local.get $x i64.const 24 i64.shr_u i64.const 255 i64.and
  local.get $x i64.const 8 i64.shr_u i64.const 65280 i64.and i64.or
  local.get $x i64.const 65280 i64.and i64.const 8 i64.shl i64.or
  local.get $x i64.const 255 i64.and i64.const 24 i64.shl i64.or
)
(func $swap64 (param $x i64) (result i64)
  local.get $x call $swap32 i64.const 32 i64.shl
  local.get $x i64.const 32 i64.shr_u call $swap32
  i64.or
)

;; The eight bytes of the string `s` from byte `i` (0 to its length) as a little-endian number; the bytes past the end are zero.
(func $str_word (param $s i64) (param $i i64) (result i64)
  (local $a i32) (local $k i32) (local $w i64) (local $j i32)
  local.get $i local.get $s i32.wrap_i64 i64.load offset=8 i64.gt_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $s i32.wrap_i64 i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $s i32.wrap_i64 local.get $i i32.wrap_i64 i32.add i32.const 16 i32.add local.set $a
  local.get $s i32.wrap_i64 i32.load offset=8 local.get $i i32.wrap_i64 i32.sub local.set $k
  local.get $k i32.const 8 i32.ge_u
  if
    local.get $a i64.load return
  end
  i64.const 0 local.set $w
  local.get $k local.set $j
  block $done
    loop $byte
      local.get $j i32.eqz br_if $done
      local.get $j i32.const 1 i32.sub local.set $j
      local.get $w i64.const 8 i64.shl
      local.get $a local.get $j i32.add i64.load8_u
      i64.or local.set $w
      br $byte
    end
  end
  local.get $w
)

;; Is byte `i` of the string `s` a UTF-8 continuation byte?
(func $continuation (param $s i32) (param $i i32) (result i32)
  local.get $s local.get $i i32.add i32.load8_u offset=16 i32.const 192 i32.and i32.const 128 i32.eq
)

;; Bytes lo..hi, both on character boundaries.
(func $byte_slice (param $s i64) (param $lo i64) (param $hi i64) (result i64)
  (local $a i32) (local $len i64)
  local.get $s i32.wrap_i64 local.tee $a i64.load offset=8 local.set $len
  block $bad
    local.get $lo local.get $hi i64.gt_u br_if $bad
    local.get $hi local.get $len i64.gt_u br_if $bad
    local.get $lo local.get $len i64.ne
    if
      local.get $a local.get $lo i32.wrap_i64 call $continuation br_if $bad
    end
    local.get $hi local.get $len i64.ne
    if
      local.get $a local.get $hi i32.wrap_i64 call $continuation br_if $bad
    end
    local.get $a i32.const 16 i32.add local.get $lo i32.wrap_i64 i32.add
    local.get $hi local.get $lo i64.sub i32.wrap_i64
    call $new_str return
  end
  str "byte range %1..%2 is not within a text of %3 bytes at character boundaries" local.get $lo local.get $hi local.get $len call $trap_fmt
  unreachable
)

(func $bytes_slice (param $s i64) (param $lo i64) (param $hi i64) (result i64)
  (local $a i32)
  local.get $lo local.get $hi i64.gt_u
  local.get $hi local.get $s i32.wrap_i64 local.tee $a i64.load offset=8 i64.gt_u
  i32.or
  if
    str "slice %1..%2 out of bounds for length %3" local.get $lo local.get $hi local.get $a i64.load offset=8 call $trap_fmt
  end
  local.get $a i32.const 16 i32.add local.get $lo i32.wrap_i64 i32.add
  local.get $hi local.get $lo i64.sub i32.wrap_i64
  call $new_str
)

;; `Buf[T]`: `[count | len | elements]`, the elements packed at `size` bytes each, the memory rounded up to
;; whole words (so copies go a word at a time).
(func $buf_new (param $n i64) (param $size i64) (result i64)
  (local $b i64) (local $a i32) (local $bytes i32) (local $k i32) (local $b64 i64)
  ;; 9.629: a negative length is `bad buffer length`; a count over the memory of a module is `out of memory` (before it is multiplied), as is a size `alloc` refuses.
  local.get $n i64.const 0 i64.lt_s
  if
    str "bad buffer length" call $trap
  end
  local.get $n i64.const 268435456 i64.gt_u
  if
    str "out of memory" call $trap
  end
  local.get $n local.get $size i64.mul i64.const 7 i64.add i64.const 3 i64.shr_u i64.const 3 i64.shl local.tee $b64
  i32.wrap_i64 local.set $bytes
  local.get $b64 i64.const 16 i64.add call $alloc_obj local.tee $b
  i32.wrap_i64 local.tee $a local.get $n i64.store offset=8
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $bytes i32.ge_u br_if $done
      local.get $a local.get $k i32.add i64.const 0 i64.store offset=16
      local.get $k i32.const 8 i32.add local.set $k
      br $top
    end
  end
  local.get $b
)

;; The buffer when this is its only owner, else a copy (the old one loses a reference).
(func $buf_unique (param $b i64) (param $size i64) (result i64)
  (local $a i32) (local $r i64) (local $c i32) (local $bytes i32) (local $k i32)
  local.get $b i32.wrap_i64 local.tee $a i64.load i64.const 1 i64.eq
  if
    local.get $b return
  end
  local.get $a i64.load offset=8 local.get $size i64.mul i64.const 7 i64.add i64.const 3 i64.shr_u i64.const 3 i64.shl
  i32.wrap_i64 local.set $bytes
  local.get $bytes i64.extend_i32_u i64.const 16 i64.add call $alloc_obj local.tee $r
  i32.wrap_i64 local.tee $c local.get $a i64.load offset=8 i64.store offset=8
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $bytes i32.ge_u br_if $done
      local.get $c local.get $k i32.add
      local.get $a local.get $k i32.add i64.load offset=16
      i64.store offset=16
      local.get $k i32.const 8 i32.add local.set $k
      br $top
    end
  end
  local.get $a local.get $a i64.load i64.const 1 i64.sub i64.store
  local.get $r
)

;; An array (an object of `words` words after its count) when this is its only owner, else a copy (the old one loses a reference).
(func $arr_unique (param $b i64) (param $words i64) (result i64)
  (local $a i32) (local $r i64) (local $c i32) (local $bytes i32) (local $k i32)
  local.get $b i32.wrap_i64 local.tee $a i64.load i64.const 1 i64.eq
  if
    local.get $b return
  end
  local.get $words i32.wrap_i64 i32.const 3 i32.shl local.set $bytes
  local.get $bytes i64.extend_i32_u i64.const 8 i64.add call $alloc_obj local.tee $r
  i32.wrap_i64 local.set $c
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $bytes i32.ge_u br_if $done
      local.get $c local.get $k i32.add
      local.get $a local.get $k i32.add i64.load offset=8
      i64.store offset=8
      local.get $k i32.const 8 i32.add local.set $k
      br $top
    end
  end
  local.get $a local.get $a i64.load i64.const 1 i64.sub i64.store
  local.get $r
)

;; The element at `i` as 64 bits: `kind` is its size, plus 16 when it is signed.
(func $buf_get (param $b i64) (param $i i64) (param $kind i64) (result i64)
  (local $a i32) (local $k i32) (local $at i32)
  local.get $i local.get $b i32.wrap_i64 local.tee $a i64.load offset=8 i64.ge_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $a i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $kind i32.wrap_i64 local.set $k
  local.get $a local.get $i i32.wrap_i64 local.get $k i32.const 15 i32.and i32.mul i32.add local.set $at
  local.get $k i32.const 1 i32.eq
  if
    local.get $at i64.load8_u offset=16 return
  end
  local.get $k i32.const 17 i32.eq
  if
    local.get $at i64.load8_s offset=16 return
  end
  local.get $k i32.const 2 i32.eq
  if
    local.get $at i64.load16_u offset=16 return
  end
  local.get $k i32.const 18 i32.eq
  if
    local.get $at i64.load16_s offset=16 return
  end
  local.get $k i32.const 4 i32.eq
  if
    local.get $at i64.load32_u offset=16 return
  end
  local.get $k i32.const 20 i32.eq
  if
    local.get $at i64.load32_s offset=16 return
  end
  local.get $at i64.load offset=16
)

;; The buffer (made unique) with the low `size` bytes of `x` stored at `i`.
(func $buf_set (param $b i64) (param $i i64) (param $x i64) (param $size i64) (result i64)
  (local $a i32) (local $k i32) (local $at i32)
  local.get $i local.get $b i32.wrap_i64 i64.load offset=8 i64.ge_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $b i32.wrap_i64 i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $b local.get $size call $buf_unique local.tee $b i32.wrap_i64 local.set $a
  local.get $size i32.wrap_i64 local.set $k
  local.get $a local.get $i i32.wrap_i64 local.get $k i32.mul i32.add local.set $at
  local.get $k i32.const 1 i32.eq
  if
    local.get $at local.get $x i64.store8 offset=16
    local.get $b return
  end
  local.get $k i32.const 2 i32.eq
  if
    local.get $at local.get $x i64.store16 offset=16
    local.get $b return
  end
  local.get $k i32.const 4 i32.eq
  if
    local.get $at local.get $x i64.store32 offset=16
    local.get $b return
  end
  local.get $at local.get $x i64.store offset=16
  local.get $b
)

;; The buffer (made unique) with `src[lo..hi]` copied to `at`.
(func $buf_copy (param $b i64) (param $at i64) (param $src i64) (param $lo i64) (param $hi i64) (param $size i64) (result i64)
  (local $a i32) (local $s i32) (local $n i32) (local $from i32) (local $to i32)
  local.get $b i32.wrap_i64 local.set $a
  local.get $src i32.wrap_i64 local.set $s
  local.get $lo local.get $hi i64.gt_u
  local.get $hi local.get $s i64.load offset=8 i64.gt_u
  i32.or
  if
    str "slice %1..%2 out of bounds for length %3" local.get $lo local.get $hi local.get $s i64.load offset=8 call $trap_fmt
  end
  local.get $at local.get $a i64.load offset=8 i64.gt_u
  if
    str "slice %1..%2 out of bounds for length %3" local.get $at local.get $at local.get $hi local.get $lo i64.sub i64.add local.get $a i64.load offset=8 call $trap_fmt
  end
  local.get $hi local.get $lo i64.sub local.get $a i64.load offset=8 local.get $at i64.sub i64.gt_u
  if
    str "slice %1..%2 out of bounds for length %3" local.get $at local.get $at local.get $hi local.get $lo i64.sub i64.add local.get $a i64.load offset=8 call $trap_fmt
  end
  local.get $b local.get $size call $buf_unique local.tee $b i32.wrap_i64 local.set $a
  local.get $hi local.get $lo i64.sub local.get $size i64.mul i32.wrap_i64 local.set $n
  local.get $s local.get $lo local.get $size i64.mul i32.wrap_i64 i32.add local.set $from
  local.get $a local.get $at local.get $size i64.mul i32.wrap_i64 i32.add local.set $to
  local.get $to local.get $from i32.sub local.get $n i32.lt_u
  if
    block $done1
      loop $top1
        local.get $n i32.eqz br_if $done1
        local.get $n i32.const 1 i32.sub local.set $n
        local.get $to local.get $n i32.add
        local.get $from local.get $n i32.add i32.load8_u offset=16
        i32.store8 offset=16
        br $top1
      end
    end
  else
    block $done2
      loop $top2
        local.get $n i32.const 8 i32.lt_u br_if $done2
        local.get $to local.get $from i64.load offset=16 i64.store offset=16
        local.get $to i32.const 8 i32.add local.set $to
        local.get $from i32.const 8 i32.add local.set $from
        local.get $n i32.const 8 i32.sub local.set $n
        br $top2
      end
    end
    block $done3
      loop $top3
        local.get $n i32.eqz br_if $done3
        local.get $to local.get $from i32.load8_u offset=16 i32.store8 offset=16
        local.get $to i32.const 1 i32.add local.set $to
        local.get $from i32.const 1 i32.add local.set $from
        local.get $n i32.const 1 i32.sub local.set $n
        br $top3
      end
    end
  end
  local.get $b
)

;; Bytes of the low 8 bits of the elements of a `List[Int]`.
(func $bytes_of (param $l i64) (result i64)
  (local $a i32) (local $n i32) (local $s i64) (local $b i32) (local $k i32)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 local.set $n
  local.get $n i64.extend_i32_u i64.const 16 i64.add call $alloc_obj local.tee $s
  i32.wrap_i64 local.tee $b local.get $n i64.extend_i32_u i64.store offset=8
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $n i32.ge_u br_if $done
      local.get $b local.get $k i32.add
      local.get $a local.get $k i32.const 3 i32.shl i32.add i64.load offset=24
      i64.store8 offset=16
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  local.get $s
)

;; The number of code points of the string `s`.
(func $count_chars (param $s i64) (result i64)
  (local $a i32) (local $len i32) (local $k i32) (local $n i64)
  local.get $s i32.wrap_i64 local.tee $a i32.load offset=8 local.set $len
  block $done
    loop $top
      local.get $k local.get $len i32.ge_u br_if $done
      local.get $a local.get $k call $continuation i32.eqz
      if
        local.get $n i64.const 1 i64.add local.set $n
      end
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  local.get $n
)

;; Code points lo..hi.
(func $str_slice (param $s i64) (param $lo i64) (param $hi i64) (result i64)
  (local $a i32) (local $len i32) (local $cur i32) (local $seen i64) (local $start i32)
  local.get $s i32.wrap_i64 local.tee $a i32.load offset=8 local.set $len
  block $bad
    local.get $lo i64.const 0 i64.lt_s br_if $bad
    local.get $lo local.get $hi i64.gt_s br_if $bad
    i32.const 0 local.set $cur
    i64.const 0 local.set $seen
    i32.const -1 local.set $start
    block $found
      loop $walk
        local.get $seen local.get $lo i64.eq
        local.get $start i32.const 0 i32.lt_s
        i32.and
        if
          local.get $cur local.set $start
        end
        local.get $seen local.get $hi i64.eq br_if $found
        local.get $cur local.get $len i32.ge_u br_if $bad
        local.get $cur i32.const 1 i32.add local.set $cur
        block $next
          loop $skip
            local.get $cur local.get $len i32.ge_u br_if $next
            local.get $a local.get $cur call $continuation i32.eqz br_if $next
            local.get $cur i32.const 1 i32.add local.set $cur
            br $skip
          end
        end
        local.get $seen i64.const 1 i64.add local.set $seen
        br $walk
      end
    end
    local.get $a i32.const 16 i32.add local.get $start i32.add
    local.get $cur local.get $start i32.sub
    call $new_str return
  end
  str "slice %1..%2 out of bounds for length %3" local.get $lo local.get $hi local.get $s call $count_chars call $trap_fmt
  unreachable
)

;; A new list holding new references (with `heap`) to elements lo..hi.
(func $list_slice (param $l i64) (param $lo i64) (param $hi i64) (param $heap i64) (result i64)
  (local $a i32) (local $n i32) (local $r i64) (local $b i32) (local $k i32) (local $e i64)
  local.get $l i32.wrap_i64 local.set $a
  local.get $lo i64.const 0 i64.lt_s
  local.get $lo local.get $hi i64.gt_s
  i32.or
  local.get $hi local.get $a i64.load offset=8 i64.gt_u
  i32.or
  if
    str "slice %1..%2 out of bounds for length %3" local.get $lo local.get $hi local.get $a i64.load offset=8 call $trap_fmt
  end
  local.get $hi local.get $lo i64.sub i32.wrap_i64 local.set $n
  local.get $n i64.extend_i32_u i64.const 3 i64.shl i64.const 24 i64.add call $alloc_obj local.tee $r
  i32.wrap_i64 local.tee $b local.get $n i64.extend_i32_u i64.store offset=8
  local.get $b local.get $n i64.extend_i32_u i64.store offset=16
  local.get $a local.get $lo i32.wrap_i64 i32.const 3 i32.shl i32.add local.set $a
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $n i32.ge_u br_if $done
      local.get $b local.get $k i32.const 3 i32.shl i32.add
      local.get $a local.get $k i32.const 3 i32.shl i32.add i64.load offset=24 local.tee $e
      i64.store offset=24
      local.get $heap i32.wrap_i64
      if
        local.get $e call $dup
      end
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  local.get $r
)

;; `List.with_capacity(n)`, or with `zeros` `List.zeros(n)`: capacity max(n, 0).
(func $list_new (param $n i64) (param $zeros i64) (result i64)
  (local $l i64) (local $a i32) (local $k i32)
  local.get $n i64.const 0 i64.lt_s
  if
    i64.const 0 local.set $n
  end
  local.get $n i64.const 268435456 i64.gt_u
  if
    str "out of memory" call $trap
  end
  local.get $n i64.const 3 i64.shl i64.const 24 i64.add call $alloc_obj local.tee $l
  i32.wrap_i64 local.tee $a local.get $n i64.store offset=16
  local.get $a i64.const 0 i64.store offset=8
  local.get $zeros i32.wrap_i64
  if
    local.get $a local.get $n i64.store offset=8
    i32.const 0 local.set $k
    block $done
      loop $top
        local.get $k i64.extend_i32_u local.get $n i64.ge_u br_if $done
        local.get $a local.get $k i32.const 3 i32.shl i32.add i64.const 0 i64.store offset=24
        local.get $k i32.const 1 i32.add local.set $k
        br $top
      end
    end
  end
  local.get $l
)

;; A list with room for `cap` elements holding the elements of `l` (new references when `heap` and
;; `l` is shared), `l` released: freed when unique (its elements moved), otherwise one reference less.
(func $regrow (param $l i64) (param $heap i64) (param $cap i64) (result i64)
  (local $a i32) (local $r i64) (local $b i32) (local $n i32) (local $k i32) (local $dup i32) (local $e i64)
  local.get $cap i64.const 3 i64.shl i64.const 24 i64.add call $alloc_obj local.tee $r
  i32.wrap_i64 local.tee $b local.get $cap i64.store offset=16
  local.get $b local.get $l i32.wrap_i64 local.tee $a i64.load offset=8 i64.store offset=8
  local.get $a i32.load offset=8 local.set $n
  local.get $heap i32.wrap_i64
  local.get $a i64.load i64.const 1 i64.ne
  i32.and local.set $dup
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $n i32.ge_u br_if $done
      local.get $b local.get $k i32.const 3 i32.shl i32.add
      local.get $a local.get $k i32.const 3 i32.shl i32.add i64.load offset=24 local.tee $e
      i64.store offset=24
      local.get $dup
      if
        local.get $e call $dup
      end
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  local.get $a i64.load i64.const 1 i64.eq
  if
    local.get $l call $free
  else
    local.get $a local.get $a i64.load i64.const 1 i64.sub i64.store
  end
  local.get $r
)

;; Append `e` (borrowed: the list keeps a new reference with `heap`); in place when the list is
;; unique and has room, otherwise into a new list with capacity max(4, 2 * len).
(func $list_push (param $l i64) (param $e i64) (param $heap i64) (result i64)
  (local $a i32) (local $n i64)
  local.get $l i32.wrap_i64 local.tee $a i64.load i64.const 1 i64.ne
  local.get $a i64.load offset=8 local.get $a i64.load offset=16 i64.ge_u
  i32.or
  if
    local.get $l local.get $heap
    local.get $a i64.load offset=8 i64.const 1 i64.shl local.tee $n
    i64.const 4 local.get $n i64.const 4 i64.gt_u select
    call $regrow local.tee $l i32.wrap_i64 local.set $a
  end
  local.get $heap i32.wrap_i64
  if
    local.get $e call $dup
  end
  local.get $a local.get $a i64.load offset=8 local.tee $n i32.wrap_i64 i32.const 3 i32.shl i32.add
  local.get $e i64.store offset=24
  local.get $a local.get $n i64.const 1 i64.add i64.store offset=8
  local.get $l
)

;; A unique list with room for `extra` more elements: `l` itself, or a copy with capacity
;; max(4, 2 * (len + extra)).
(func $unique (param $l i64) (param $heap i64) (param $extra i64) (result i64)
  (local $a i32) (local $n i64)
  local.get $l i32.wrap_i64 local.tee $a i64.load i64.const 1 i64.eq
  local.get $a i64.load offset=8 local.get $extra i64.add local.get $a i64.load offset=16 i64.le_u
  i32.and
  if
    local.get $l return
  end
  local.get $l local.get $heap
  local.get $a i64.load offset=8 local.get $extra i64.add i64.const 1 i64.shl local.tee $n
  i64.const 4 local.get $n i64.const 4 i64.gt_u select
  call $regrow
)

;; The pair `(first, second)` as a new tuple.
(func $pair (param $first i64) (param $second i64) (result i64)
  (local $t i64)
  i64.const 24 call $alloc_obj local.tee $t
  i32.wrap_i64 local.get $first i64.store offset=8
  local.get $t i32.wrap_i64 local.get $second i64.store offset=16
  local.get $t
)

;; Insert `e` (borrowed) at `i`: `((), list)`.
(func $list_insert (param $l i64) (param $i i64) (param $e i64) (param $heap i64) (result i64)
  (local $a i32) (local $k i32) (local $at i32)
  local.get $i local.get $l i32.wrap_i64 i64.load offset=8 i64.gt_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $l i32.wrap_i64 i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $l local.get $heap i64.const 1 call $unique local.tee $l
  i32.wrap_i64 local.tee $a i32.load offset=8 local.set $k
  local.get $i i32.wrap_i64 local.set $at
  block $done
    loop $top
      local.get $k local.get $at i32.le_u br_if $done
      local.get $a local.get $k i32.const 3 i32.shl i32.add
      local.get $a local.get $k i32.const 3 i32.shl i32.add i64.load offset=16
      i64.store offset=24
      local.get $k i32.const 1 i32.sub local.set $k
      br $top
    end
  end
  local.get $a local.get $at i32.const 3 i32.shl i32.add local.get $e i64.store offset=24
  local.get $heap i32.wrap_i64
  if
    local.get $e call $dup
  end
  local.get $a local.get $a i64.load offset=8 i64.const 1 i64.add i64.store offset=8
  i64.const 0 local.get $l call $pair
)

;; Take the element at `i` out: `(element, list)`.
(func $list_remove (param $l i64) (param $i i64) (param $heap i64) (result i64)
  (local $a i32) (local $k i32) (local $n i32) (local $e i64)
  local.get $i local.get $l i32.wrap_i64 i64.load offset=8 i64.ge_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $l i32.wrap_i64 i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $l local.get $heap i64.const 0 call $unique local.tee $l
  i32.wrap_i64 local.tee $a local.get $i i32.wrap_i64 local.tee $k i32.const 3 i32.shl i32.add i64.load offset=24 local.set $e
  local.get $a local.get $a i32.load offset=8 i32.const 1 i32.sub local.tee $n i64.extend_i32_u i64.store offset=8
  block $done
    loop $top
      local.get $k local.get $n i32.ge_u br_if $done
      local.get $a local.get $k i32.const 3 i32.shl i32.add
      local.get $a local.get $k i32.const 3 i32.shl i32.add i64.load offset=32
      i64.store offset=24
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  local.get $e local.get $l call $pair
)

;; Replace the element at `i` by `e` (borrowed); the replaced one is left at 152 for the caller to
;; release when `heap`.
(func $list_set (param $l i64) (param $i i64) (param $e i64) (param $heap i64) (result i64)
  (local $a i32)
  local.get $i local.get $l i32.wrap_i64 local.tee $a i64.load offset=8 i64.ge_u
  if
    str "index %1 out of bounds for length %2" local.get $i local.get $a i64.load offset=8 i64.const 0 call $trap_fmt
  end
  local.get $a i64.load i64.const 1 i64.ne
  if
    local.get $l local.get $heap i64.const 0 call $unique local.tee $l i32.wrap_i64 local.set $a
  end
  local.get $a local.get $i i32.wrap_i64 i32.const 3 i32.shl i32.add local.tee $a
  i64.load offset=24 local.set $i
  i32.const 152 local.get $i i64.store
  local.get $a local.get $e i64.store offset=24
  local.get $heap i32.wrap_i64
  if
    local.get $e call $dup
  end
  local.get $l
)

;; Element-wise equality: 0 = words, 1 = strings, 2 = floats (IEEE ==).
(func $list_eq (param $x i64) (param $y i64) (param $mode i64) (result i64)
  (local $a i32) (local $b i32) (local $n i32) (local $k i32) (local $p i32)
  local.get $x i32.wrap_i64 local.tee $a i64.load offset=8
  local.get $y i32.wrap_i64 local.tee $b i64.load offset=8
  i64.ne
  if
    i64.const 0 return
  end
  local.get $a i32.load offset=8 local.set $n
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $n i32.ge_u br_if $done
      local.get $k i32.const 3 i32.shl local.set $p
      local.get $mode i64.const 1 i64.eq
      if
        local.get $a local.get $p i32.add i64.load offset=24
        local.get $b local.get $p i32.add i64.load offset=24
        call $str_eq i64.eqz
        if
          i64.const 0 return
        end
      else
        local.get $mode i64.const 2 i64.eq
        if
          local.get $a local.get $p i32.add f64.load offset=24
          local.get $b local.get $p i32.add f64.load offset=24
          f64.eq i32.eqz
          if
            i64.const 0 return
          end
        else
          local.get $a local.get $p i32.add i64.load offset=24
          local.get $b local.get $p i32.add i64.load offset=24
          i64.ne
          if
            i64.const 0 return
          end
        end
      end
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  i64.const 1
)

(func $sum_int (param $l i64) (result i64)
  (local $a i32) (local $end i32) (local $s i64) (local $x i64) (local $r i64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  i64.const 0 local.set $s
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $s local.get $a i64.load offset=24 local.tee $x i64.add local.set $r
      local.get $s local.get $r i64.xor local.get $x local.get $r i64.xor i64.and i64.const 0 i64.lt_s
      if
        str "integer overflow: does not fit in Int" call $trap
      end
      local.get $r local.set $s
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $s
)

;; `t + xs[lo] + ... + xs[len - 1]` (a summing loop the optimizer replaced), trapping where one addition overflows.
(func $sum_from (param $l i64) (param $lo i64) (param $t i64) (result i64)
  (local $a i32) (local $end i32) (local $s i64) (local $x i64) (local $r i64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  local.get $lo i64.const 0 i64.gt_s
  if
    local.get $a local.get $lo i32.wrap_i64 i32.const 3 i32.shl i32.add local.set $a
  end
  local.get $t local.set $s
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $s local.get $a i64.load offset=24 local.tee $x i64.add local.set $r
      local.get $s local.get $r i64.xor local.get $x local.get $r i64.xor i64.and i64.const 0 i64.lt_s
      if
        str "integer overflow: does not fit in Int" call $trap
      end
      local.get $r local.set $s
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $s
)

;; V.3a: strided `t + xs[lo] + xs[lo + step] + ...`, trapping on overflow.
(func $sum_step (param $l i64) (param $lo i64) (param $t i64) (param $step i64) (result i64)
  (local $a i32) (local $n i64) (local $k i64) (local $s i64) (local $x i64) (local $r i64)
  local.get $l i32.wrap_i64 local.tee $a i64.load offset=8 local.set $n
  local.get $lo local.set $k
  local.get $k i64.const 0 i64.lt_s
  if
    i64.const 0 local.set $k
  end
  local.get $t local.set $s
  block $done
    loop $top
      local.get $k local.get $n i64.ge_s br_if $done
      local.get $a local.get $k i32.wrap_i64 i32.const 3 i32.shl i32.add i64.load offset=24 local.tee $x
      local.get $s i64.add local.set $r
      local.get $s local.get $r i64.xor local.get $x local.get $r i64.xor i64.and i64.const 0 i64.lt_s
      if
        str "integer overflow: does not fit in Int" call $trap
      end
      local.get $r local.set $s
      local.get $k local.get $step i64.add local.set $k
      br $top
    end
  end
  local.get $s
)

;; V.3a: `c + count(xs[lo..] satisfying op with val)`, trapping on overflow.
(func $count_from (param $l i64) (param $lo i64) (param $c i64) (param $op i64) (param $val i64) (result i64)
  (local $a i32) (local $n i64) (local $k i64) (local $s i64) (local $x i64) (local $hit i32)
  local.get $l i32.wrap_i64 local.tee $a i64.load offset=8 local.set $n
  local.get $lo local.set $k
  local.get $k i64.const 0 i64.lt_s
  if
    i64.const 0 local.set $k
  end
  local.get $c local.set $s
  block $done
    loop $top
      local.get $k local.get $n i64.ge_s br_if $done
      local.get $a local.get $k i32.wrap_i64 i32.const 3 i32.shl i32.add i64.load offset=24 local.set $x
      local.get $op i64.const 0 i64.eq
      if (result i32)
        local.get $x local.get $val i64.eq
      else
        local.get $op i64.const 1 i64.eq
        if (result i32)
          local.get $x local.get $val i64.ne
        else
          local.get $op i64.const 2 i64.eq
          if (result i32)
            local.get $x local.get $val i64.gt_s
          else
            local.get $op i64.const 3 i64.eq
            if (result i32)
              local.get $x local.get $val i64.lt_s
            else
              local.get $op i64.const 4 i64.eq
              if (result i32)
                local.get $x local.get $val i64.ge_s
              else
                local.get $x local.get $val i64.le_s
              end
            end
          end
        end
      end
      if
        local.get $s i64.const 9223372036854775807 i64.eq
        if
          str "integer overflow: does not fit in Int" call $trap
        end
        local.get $s i64.const 1 i64.add local.set $s
      end
      local.get $k i64.const 1 i64.add local.set $k
      br $top
    end
  end
  local.get $s
)

;; V.3a: minimum/maximum of a non-empty `List[Int]`.
(func $min_int (param $l i64) (result i64)
  (local $a i32) (local $end i32) (local $b i64) (local $x i64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  local.get $a i64.load offset=24 local.set $b
  local.get $a i32.const 8 i32.add local.set $a
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $a i64.load offset=24 local.tee $x local.get $b i64.lt_s
      if
        local.get $x local.set $b
      end
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $b
)

(func $max_int (param $l i64) (result i64)
  (local $a i32) (local $end i32) (local $b i64) (local $x i64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  local.get $a i64.load offset=24 local.set $b
  local.get $a i32.const 8 i32.add local.set $a
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $a i64.load offset=24 local.tee $x local.get $b i64.gt_s
      if
        local.get $x local.set $b
      end
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $b
)

;; V.3a: totalOrder key of f64 bits (matching `Int.cmp_f64`: all NaNs above +inf, -0.0 < +0.0).
(func $f64_key (param $b i64) (result i64)
  local.get $b i64.const 9223372036854775807 i64.and i64.const 9218868437227405312 i64.gt_u
  if
    i64.const 9221120237041090560 return
  end
  local.get $b local.get $b i64.const 63 i64.shr_s i64.const 1 i64.shr_u i64.xor
)

(func $min_float (param $l i64) (result f64)
  (local $a i32) (local $end i32) (local $b i64) (local $bk i64) (local $x i64) (local $xk i64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  local.get $a i64.load offset=24 local.tee $b call $f64_key local.set $bk
  local.get $a i32.const 8 i32.add local.set $a
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $a i64.load offset=24 local.tee $x call $f64_key local.tee $xk local.get $bk i64.lt_s
      if
        local.get $x local.set $b
        local.get $xk local.set $bk
      end
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $b f64.reinterpret_i64
)

(func $max_float (param $l i64) (result f64)
  (local $a i32) (local $end i32) (local $b i64) (local $bk i64) (local $x i64) (local $xk i64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  local.get $a i64.load offset=24 local.tee $b call $f64_key local.set $bk
  local.get $a i32.const 8 i32.add local.set $a
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $a i64.load offset=24 local.tee $x call $f64_key local.tee $xk local.get $bk i64.gt_s
      if
        local.get $x local.set $b
        local.get $xk local.set $bk
      end
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $b f64.reinterpret_i64
)

;; The sum of a list of singles (each held as a double): every partial sum is rounded to single.
(func $sum_f32 (param $l i64) (result f64)
  (local $a i32) (local $end i32) (local $s f64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $s local.get $a f64.load offset=24 f64.add f32.demote_f64 f64.promote_f32 local.set $s
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $s
)

(func $sum_float (param $l i64) (result f64)
  (local $a i32) (local $end i32) (local $s f64)
  local.get $l i32.wrap_i64 local.tee $a i32.load offset=8 i32.const 3 i32.shl local.get $a i32.add local.set $end
  block $done
    loop $top
      local.get $a local.get $end i32.ge_u br_if $done
      local.get $s local.get $a f64.load offset=24 f64.add local.set $s
      local.get $a i32.const 8 i32.add local.set $a
      br $top
    end
  end
  local.get $s
)

;; 64-bit products that trap on overflow, signed and unsigned.
(func $mul_s (param $x i64) (param $y i64) (result i64)
  (local $r i64)
  local.get $x local.get $y i64.mul local.set $r
  ;; Both within 32 bits: the product fits.
  local.get $x i64.const 2147483648 i64.add i64.const 4294967296 i64.lt_u
  local.get $y i64.const 2147483648 i64.add i64.const 4294967296 i64.lt_u
  i32.and
  if
    local.get $r return
  end
  local.get $x i64.const -1 i64.eq
  if
    local.get $y i64.const -9223372036854775808 i64.eq
    if
      str "integer overflow: does not fit in Int" call $trap
    end
    local.get $r return
  end
  local.get $x i64.eqz
  if
    local.get $r return
  end
  local.get $r local.get $x i64.div_s local.get $y i64.ne
  if
    str "integer overflow: does not fit in Int" call $trap
  end
  local.get $r
)

(func $mul_u (param $x i64) (param $y i64) (result i64)
  (local $r i64)
  local.get $x local.get $y i64.mul local.set $r
  local.get $x i64.eqz
  if
    local.get $r return
  end
  local.get $r local.get $x i64.div_u local.get $y i64.ne
  if
    str "integer overflow: does not fit in U64" call $trap
  end
  local.get $r
)

;; Length of the NUL-terminated bytes at `p`.
(func $c_len (param $p i32) (result i32)
  (local $n i32)
  block $done
    loop $top
      local.get $p local.get $n i32.add i32.load8_u i32.eqz br_if $done
      local.get $n i32.const 1 i32.add local.set $n
      br $top
    end
  end
  local.get $n
)

;; The command-line arguments without the program name, as a `List[Str]`.
(func $args (result i64)
  (local $argc i32) (local $argv i64) (local $buf i64) (local $l i64) (local $n i32) (local $k i32) (local $p i32)
  i32.const 176 i32.const 180 call $args_sizes_get drop
  i32.const 176 i32.load local.set $argc
  local.get $argc i64.extend_i32_u i64.const 2 i64.shl i64.const 8 i64.add call $alloc local.set $argv
  i32.const 180 i32.load i64.extend_i32_u i64.const 8 i64.add call $alloc local.set $buf
  local.get $argv i32.wrap_i64 local.get $buf i32.wrap_i64 call $args_get drop
  local.get $argc i32.const 1 i32.sub i32.const 0 local.get $argc i32.const 0 i32.gt_u select local.set $n
  local.get $n i64.extend_i32_u i64.const 0 call $list_new local.set $l
  i32.const 0 local.set $k
  block $done
    loop $top
      local.get $k local.get $n i32.ge_u br_if $done
      local.get $l i32.wrap_i64 local.get $k i32.const 3 i32.shl i32.add
      local.get $argv i32.wrap_i64 local.get $k i32.const 2 i32.shl i32.add i32.load offset=4 local.tee $p
      local.get $p call $c_len call $new_str
      i64.store offset=24
      local.get $k i32.const 1 i32.add local.set $k
      br $top
    end
  end
  local.get $l i32.wrap_i64 local.get $n i64.extend_i32_u i64.store offset=8
  local.get $argv call $free
  local.get $buf call $free
  local.get $l
)

;; `(found, value)` of the environment variable `name`.
(func $env_get (param $name i64) (result i64)
  (local $count i32) (local $envp i64) (local $buf i64) (local $k i32) (local $p i32) (local $na i32) (local $nl i32) (local $j i32) (local $r i64)
  i32.const 176 i32.const 180 call $environ_sizes_get drop
  i32.const 176 i32.load local.set $count
  local.get $count i64.extend_i32_u i64.const 2 i64.shl i64.const 8 i64.add call $alloc local.set $envp
  i32.const 180 i32.load i64.extend_i32_u i64.const 8 i64.add call $alloc local.set $buf
  local.get $envp i32.wrap_i64 local.get $buf i32.wrap_i64 call $environ_get drop
  local.get $name i32.wrap_i64 local.tee $na i32.load offset=8 local.set $nl
  local.get $na i32.const 16 i32.add local.set $na
  i64.const 0 local.set $r
  i32.const 0 local.set $k
  block $done
    loop $entry
      local.get $k local.get $count i32.ge_u br_if $done
      local.get $envp i32.wrap_i64 local.get $k i32.const 2 i32.shl i32.add i32.load local.set $p
      local.get $k i32.const 1 i32.add local.set $k
      i32.const 0 local.set $j
      block $differ
        loop $byte
          local.get $j local.get $nl i32.ge_u
          if
            local.get $p local.get $j i32.add i32.load8_u i32.const 61 i32.ne br_if $differ
            local.get $p local.get $j i32.add i32.const 1 i32.add local.tee $p
            local.get $p call $c_len call $new_str local.set $r
            br $done
          end
          local.get $p local.get $j i32.add i32.load8_u
          local.get $na local.get $j i32.add i32.load8_u
          i32.ne br_if $differ
          local.get $j i32.const 1 i32.add local.set $j
          br $byte
        end
      end
      br $entry
    end
  end
  local.get $envp call $free
  local.get $buf call $free
  local.get $r i64.eqz
  if
    i64.const 0 i32.const 0 i32.const 0 call $new_str call $pair return
  end
  i64.const 1 local.get $r call $pair
)

(func $clock (param $id i32) (result i64)
  local.get $id i64.const 1 i32.const 184 call $clock_time_get drop
  i32.const 184 i64.load
)

;;@sim ;; Deterministic simulation runtime (7.8a): memory words 360-407.
;;@sim ;; 360: init (0 uninit, 1 inactive, 2 active), 368: splitmix64 state, 376: virtual clock (ns),
;;@sim ;; 384: FNV-1a trace hash, 392: entries, 400: flags (bit 0 clean, bit 1 race, bit 2 report).
;;@sim (func $sim_mix (param $h i64) (param $v i64) (result i64)
;;@sim local.get $h local.get $v i64.xor i64.const 1099511628211 i64.mul
;;@sim )

;;@sim (func $sim_finish (param $z i64) (result i64)
;;@sim local.get $z local.get $z i64.const 30 i64.shr_u i64.xor i64.const -4658895280553007687 i64.mul local.set $z
;;@sim local.get $z local.get $z i64.const 27 i64.shr_u i64.xor i64.const -7723592293110705685 i64.mul local.set $z
;;@sim local.get $z local.get $z i64.const 31 i64.shr_u i64.xor
;;@sim )

;;@sim (func $sim_match_prefix (param $p i32) (param $s i64) (result i32)
;;@sim (local $sa i32) (local $sl i32) (local $j i32)
;;@sim local.get $s i32.wrap_i64 local.tee $sa i32.load offset=8 local.set $sl
;;@sim local.get $sa i32.const 16 i32.add local.set $sa
;;@sim i32.const 0 local.set $j
;;@sim block $done
;;@sim loop $byte
;;@sim local.get $j local.get $sl i32.ge_u
;;@sim if
;;@sim local.get $p local.get $sl i32.add return
;;@sim end
;;@sim local.get $p local.get $j i32.add i32.load8_u
;;@sim local.get $sa local.get $j i32.add i32.load8_u
;;@sim i32.ne br_if $done
;;@sim local.get $j i32.const 1 i32.add local.set $j
;;@sim br $byte
;;@sim end
;;@sim end
;;@sim i32.const 0
;;@sim )

;;@sim (func $sim_init
;;@sim (local $count i32) (local $envp i64) (local $buf i64) (local $k i32) (local $p i32) (local $v i32)
;;@sim (local $acc i64) (local $d i64) (local $n i32) (local $bad i32)
;;@sim i32.const 360 i64.const 1 i64.store
;;@sim i32.const 400 i64.const 0 i64.store
;;@sim i32.const 176 i32.const 180 call $environ_sizes_get drop
;;@sim i32.const 176 i32.load local.set $count
;;@sim local.get $count i32.eqz
;;@sim if
;;@sim return
;;@sim end
;;@sim local.get $count i64.extend_i32_u i64.const 2 i64.shl i64.const 8 i64.add call $alloc local.set $envp
;;@sim i32.const 180 i32.load i64.extend_i32_u i64.const 8 i64.add call $alloc local.set $buf
;;@sim local.get $envp i32.wrap_i64 local.get $buf i32.wrap_i64 call $environ_get drop
;;@sim i32.const 0 local.set $k
;;@sim block $done
;;@sim loop $entry
;;@sim local.get $k local.get $count i32.ge_u br_if $done
;;@sim local.get $envp i32.wrap_i64 local.get $k i32.const 2 i32.shl i32.add i32.load local.set $p
;;@sim local.get $k i32.const 1 i32.add local.set $k
;;@sim local.get $p str "SIQ_SIM_SEED=" call $sim_match_prefix local.tee $v
;;@sim if
;;@sim i64.const 0 local.set $acc
;;@sim i32.const 0 local.set $n
;;@sim i32.const 0 local.set $bad
;;@sim block $pdone
;;@sim loop $pdigit
;;@sim local.get $v local.get $n i32.add i32.load8_u i64.extend_i32_u local.set $d
;;@sim local.get $d i64.eqz br_if $pdone
;;@sim local.get $d i64.const 48 i64.sub local.set $d
;;@sim local.get $d i64.const 9 i64.gt_u
;;@sim if
;;@sim i32.const 1 local.set $bad br $pdone
;;@sim end
;;@sim local.get $acc i64.const 922337203685477580 i64.gt_u
;;@sim if
;;@sim i32.const 1 local.set $bad br $pdone
;;@sim end
;;@sim local.get $acc i64.const 922337203685477580 i64.eq
;;@sim if
;;@sim local.get $d i64.const 7 i64.gt_u
;;@sim if
;;@sim i32.const 1 local.set $bad br $pdone
;;@sim end
;;@sim end
;;@sim local.get $acc i64.const 10 i64.mul local.get $d i64.add local.set $acc
;;@sim local.get $n i32.const 1 i32.add local.set $n
;;@sim br $pdigit
;;@sim end
;;@sim end
;;@sim local.get $bad i32.eqz
;;@sim if
;;@sim local.get $n i32.const 0 i32.gt_s
;;@sim if
;;@sim i32.const 368
;;@sim local.get $acc i64.const -7046029254386353131 i64.mul i64.const 2463534242 i64.xor call $sim_finish
;;@sim i64.store
;;@sim i32.const 376 i64.const 0 i64.store
;;@sim i32.const 384 i64.const -5808594256549268794 i64.store
;;@sim i32.const 392 i64.const 0 i64.store
;;@sim i32.const 360 i64.const 2 i64.store
;;@sim end
;;@sim end
;;@sim end
;;@sim local.get $p str "SIQ_SIM_CLEAN=" call $sim_match_prefix local.tee $v
;;@sim if
;;@sim local.get $v i32.load8_u i32.const 49 i32.eq
;;@sim if
;;@sim local.get $v i32.const 1 i32.add i32.load8_u i32.eqz
;;@sim if
;;@sim i32.const 400 i32.const 400 i64.load i64.const 1 i64.or i64.store
;;@sim end
;;@sim end
;;@sim end
;;@sim local.get $p str "SIQ_SIM_RACE=" call $sim_match_prefix local.tee $v
;;@sim if
;;@sim local.get $v i32.load8_u i32.const 49 i32.eq
;;@sim if
;;@sim local.get $v i32.const 1 i32.add i32.load8_u i32.eqz
;;@sim if
;;@sim i32.const 400 i32.const 400 i64.load i64.const 2 i64.or i64.store
;;@sim end
;;@sim end
;;@sim end
;;@sim local.get $p str "SIQ_SIM_REPORT=" call $sim_match_prefix local.tee $v
;;@sim if
;;@sim local.get $v i32.load8_u i32.const 49 i32.eq
;;@sim if
;;@sim local.get $v i32.const 1 i32.add i32.load8_u i32.eqz
;;@sim if
;;@sim i32.const 400 i32.const 400 i64.load i64.const 4 i64.or i64.store
;;@sim end
;;@sim end
;;@sim end
;;@sim br $entry
;;@sim end
;;@sim end
;;@sim local.get $envp call $free
;;@sim local.get $buf call $free
;;@sim )

;;@sim (func $sim_ensure
;;@sim i32.const 360 i64.load i64.eqz
;;@sim if
;;@sim call $sim_init
;;@sim end
;;@sim i32.const 360 i64.load i64.const 2 i64.ne
;;@sim if
;;@sim str "a program built with `--sim` needs SIQ_SIM_SEED, a number from 0 to 9223372036854775807" call $trap
;;@sim end
;;@sim )

;;@sim ;; With SIQ_SIM_REPORT=1, the last line of the run on standard error: "\n__siq_sim_trace__ <hex16>\n" (`simrt.sq`, `sim_report`). It never asks `$sim_ensure`, which
;;@sim ;; traps when there is no seed: a trap reports. The digits are written at 200.
;;@sim (func $sim_report
;;@sim (local $h i64) (local $k i32) (local $d i32)
;;@sim i32.const 360 i64.load i64.const 2 i64.ne
;;@sim if
;;@sim return
;;@sim end
;;@sim i32.const 400 i64.load i64.const 4 i64.and i64.eqz
;;@sim if
;;@sim return
;;@sim end
;;@sim i32.const 384 i64.load local.set $h
;;@sim loop $digit
;;@sim local.get $h i64.const 60 i64.shr_u i32.wrap_i64 local.set $d
;;@sim i32.const 200 local.get $k i32.add
;;@sim local.get $d i32.const 48 i32.add local.get $d i32.const 87 i32.add local.get $d i32.const 10 i32.lt_u select
;;@sim i32.store8
;;@sim local.get $h i64.const 4 i64.shl local.set $h
;;@sim local.get $k i32.const 1 i32.add local.tee $k
;;@sim i32.const 16 i32.lt_u br_if $digit
;;@sim end
;;@sim i32.const 216 i32.const 10 i32.store8
;;@sim i32.const 2 str "\n__siq_sim_trace__ " call $write_str
;;@sim i32.const 2 i32.const 200 i32.const 17 call $write_bytes
;;@sim )

;;@sim (func $sim_draw (param $n i64) (result i64)
;;@sim (local $x i64) (local $k i64) (local $h i64)
;;@sim call $sim_ensure
;;@sim i32.const 360 i64.load i64.const 2 i64.ne
;;@sim if
;;@sim i64.const -1 return
;;@sim end
;;@sim local.get $n i64.const -1 i64.eq
;;@sim if
;;@sim i32.const 400 i64.load i64.const 1 i64.and i64.const 1 i64.xor return
;;@sim end
;;@sim local.get $n i64.const -2 i64.eq
;;@sim if
;;@sim i32.const 400 i64.load i64.const 1 i64.shr_u i64.const 1 i64.and return
;;@sim end
;;@sim local.get $n i64.const -3 i64.eq
;;@sim if
;;@sim i32.const 384 i64.load return
;;@sim end
;;@sim local.get $n i64.const -4 i64.eq
;;@sim if
;;@sim i32.const 392 i64.load return
;;@sim end
;;@sim local.get $n i64.const -5 i64.eq
;;@sim if
;;@sim i32.const 408 i64.load return
;;@sim end
;;@sim local.get $n i64.const -6 i64.eq
;;@sim if
;;@sim i32.const 408 i64.const 0 i64.store i64.const 0 return
;;@sim end
;;@sim local.get $n i64.const -10 i64.eq local.get $n i64.const -11 i64.eq i32.or
;;@sim if
;;@sim i64.const 1 return
;;@sim end
;;@sim local.get $n i64.const 1 i64.le_s
;;@sim if
;;@sim i64.const 0 return
;;@sim end
;;@sim i32.const 368 i64.load i64.const -7046029254386353131 i64.add local.set $x
;;@sim i32.const 368 local.get $x i64.store
;;@sim local.get $x call $sim_finish i64.const 9223372036854775807 i64.and local.get $n i64.rem_s local.set $k
;;@sim i32.const 384 i64.load i64.const 1 call $sim_mix local.get $n call $sim_mix local.get $k call $sim_mix local.set $h
;;@sim i32.const 384 local.get $h i64.store
;;@sim i32.const 392 i32.const 392 i64.load i64.const 1 i64.add i64.store
;;@sim local.get $k
;;@sim )

;;@sim (func $sim_note_print (param $s i64) (param $code i64)
;;@sim (local $h i64)
;;@sim call $sim_ensure
;;@sim i32.const 360 i64.load i64.const 2 i64.ne
;;@sim if
;;@sim return
;;@sim end
;;@sim i32.const 384 i64.load i64.const 6 call $sim_mix local.get $code call $sim_mix
;;@sim local.get $s i32.wrap_i64 i64.load offset=8 call $sim_mix local.set $h
;;@sim i32.const 384 local.get $h i64.store
;;@sim i32.const 392 i32.const 392 i64.load i64.const 1 i64.add i64.store
;;@sim )

(func $monotonic (result i64)
;;@sim (local $t i64)
;;@sim call $sim_ensure
;;@sim i32.const 360 i64.load i64.const 2 i64.eq
;;@sim if
;;@sim i32.const 376 i64.load local.set $t
;;@sim i32.const 384 i32.const 384 i64.load i64.const 2 call $sim_mix local.get $t call $sim_mix i64.store
;;@sim i32.const 392 i32.const 392 i64.load i64.const 1 i64.add i64.store
;;@sim local.get $t return
;;@sim end
  i32.const 1 call $clock
)

(func $wall (result i64)
;;@sim (local $t i64)
;;@sim call $sim_ensure
;;@sim i32.const 360 i64.load i64.const 2 i64.eq
;;@sim if
;;@sim i32.const 376 i64.load local.set $t
;;@sim i32.const 384 i32.const 384 i64.load i64.const 3 call $sim_mix local.get $t call $sim_mix i64.store
;;@sim i32.const 392 i32.const 392 i64.load i64.const 1 i64.add i64.store
;;@sim local.get $t i64.const 1700000000000000000 i64.add return
;;@sim end
  i32.const 0 call $clock
)

;; `n` bytes from the system's random number generator (`random_get`), as a `Bytes` object; a failure of the system traps.
(func $random (param $n i64) (result i64)
  (local $s i64) (local $p i32) (local $left i32) (local $k i32)
;;@sim (local $raw i64)
;;@sim call $sim_ensure
;;@sim local.get $n local.set $raw
  local.get $n i64.const 0 i64.lt_s
  if
    i64.const 0 local.set $n
  end
  local.get $n i64.const 16 i64.add call $alloc_obj local.set $s
  local.get $s i32.wrap_i64 local.get $n i64.store offset=8
  local.get $s i32.wrap_i64 i32.const 16 i32.add local.set $p
  local.get $n i32.wrap_i64 local.set $left
;;@sim i32.const 360 i64.load i64.const 2 i64.eq
;;@sim if
;;@sim block $sdone
;;@sim loop $stop
;;@sim local.get $left i32.eqz br_if $sdone
;;@sim local.get $p i64.const 256 call $sim_draw i32.wrap_i64 i32.store8
;;@sim local.get $p i32.const 1 i32.add local.set $p
;;@sim local.get $left i32.const 1 i32.sub local.set $left
;;@sim br $stop
;;@sim end
;;@sim end
;;@sim i32.const 384 i32.const 384 i64.load i64.const 5 call $sim_mix local.get $raw call $sim_mix i64.store
;;@sim i32.const 392 i32.const 392 i64.load i64.const 1 i64.add i64.store
;;@sim local.get $s return
;;@sim end
  block $done
    loop $top
      local.get $left i32.eqz br_if $done
      local.get $left i32.const 65536 local.get $left i32.const 65536 i32.lt_u select local.set $k
      local.get $p local.get $k call $random_get
      if
        str "the system's random number generator failed" call $trap
      end
      local.get $p local.get $k i32.add local.set $p
      local.get $left local.get $k i32.sub local.set $left
      br $top
    end
  end
  local.get $s
)

;; Wait `nanos` nanoseconds (a relative clock subscription of `poll_oneoff`).
(func $sleep (param $nanos i64)
;;@sim (local $d i64)
;;@sim call $sim_ensure
;;@sim i32.const 360 i64.load i64.const 2 i64.eq
;;@sim if
;;@sim local.get $nanos i64.const 0 i64.gt_s
;;@sim if (result i64)
;;@sim local.get $nanos
;;@sim else
;;@sim i64.const 0
;;@sim end
;;@sim local.set $d
;;@sim i32.const 376 i32.const 376 i64.load local.get $d i64.add i64.store
;;@sim i32.const 384 i32.const 384 i64.load i64.const 4 call $sim_mix local.get $d call $sim_mix i64.store
;;@sim i32.const 392 i32.const 392 i64.load i64.const 1 i64.add i64.store
;;@sim return
;;@sim end
  local.get $nanos i64.const 0 i64.le_s
  if
    return
  end
  i32.const 256 i64.const 0 i64.store
  i32.const 264 i64.const 0 i64.store
  i32.const 272 i64.const 1 i64.store
  i32.const 280 local.get $nanos i64.store
  i32.const 288 i64.const 0 i64.store
  i32.const 296 i64.const 0 i64.store
  i32.const 256 i32.const 320 i32.const 1 i32.const 352 call $poll_oneoff drop
)

;; `task.sys_poll` without sockets: nothing is ready.
(func $poll_none (param $sockets i64) (param $ms i64) (result i64)
  i64.const 0 i64.const 0 call $list_new
)

(func $leaks
  i32.const 8 i64.load i64.const 0 i64.ne
  if
    str "memory leaked: objects are still alive at exit" i64.const 102 call $trap_code
  end
)
