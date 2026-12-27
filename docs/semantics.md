# Semantics of Siqod

What a program means: numbered rules with stable IDs. Covers tasks 9.467 (prose semantics) and 9.146 (what memory safety rests on). It is not a mechanised proof.

**Authority.** The compiler (`selfhost/src`), the sheets in `spec/` and the tests are the sources. Where this text and the compiler differ, one of them has a defect: [section 13](#13-open-points) lists the differences known now. Reasons for the rules are in `docs/design.md`.

**Citations.** `file.rs::test` is a test in `compiler/tests`; `diag/x.sq`, `standalone/x.sq` and `lib/x.sq` are files there. *Probe* means the rule was observed on `siq run` and on native x86-64 Windows builds (with and without the optimizer) while writing, and no test was found that pins it. Unless a rule says otherwise, the interpreter, native code and wasm give the same output and exit status.

## 1. Values and copying

- **V1** Every value is a value: `let b = a` is a logical copy, and a change through one name is never seen through another (lists, maps, structs, tuples, text, `Opt`). Sharing for cheap copies (reference counts, copy on write) is not observable. `run.rs::value_semantics`, `places.rs::rows_stored_in_loops_keep_value_semantics`, `str_append.rs::appending_to_a_text_keeps_it_a_value_on_every_backend`.
- **V2** `Shared[T]` and `Atomic[T]` are the only handles to one changing value: a copy of the handle sees the same value. `get()` returns a copy. `diag/e0464_e0465_e0466_threads.sq`; probe.
- **V3** A parameter `x: T` is read-only. `mut x: T` changes the caller's variable, field or element; `own x: T` takes the value. The mode is written at the call too (`f(mut x)`, `f(own x)`). `diag/e0405_modes.sq`.
- **V4** After `f(own x)` the variable is dead until assigned again (`E0450`); `own` of a field or a temporary passes a copy. The fix offered is `.clone()`, with `@derive(Clone)` where the type lacks it (`fix_hides.rs::the_copy_of_a_moved_value_compiles`). `diag/e0450_moves.sq`.
- **V5** While a place is lent as `mut`, the same call cannot reach it another way (`E0452`); two elements with non-literal indexes count as the same place. `diag/e0452_deep_places.sq`, `diag/e0452_field_read.sq`.
- **V6** A collection being iterated is the value it had when the loop began: changing the variable inside the loop does not change what is iterated. The bounds of `for i in a..b` are computed once. Probe.
- **V7** A binding of a `match` or `let` pattern is a copy; reassigning the scrutinee does not change it. Probe.

## 2. Evaluation order

- **EV1** Operands, call arguments, list elements, tuple elements and interpolation holes are evaluated left to right; the fields of a struct literal in the order written, not declared. The function expression of a call comes before its arguments. Probe.
- **EV2** A call reads the places it may change (`mut self` receiver, `mut` arguments) after all other arguments, so `m.f(m.g())` sees what `g` changed. A read-only receiver is read first. `diff.rs` with `standalone/mut_receiver_late.sq`.
- **EV3** In an assignment or compound assignment each index of the place is evaluated once, left to right, then the right side, then the store. A tuple assignment evaluates all its places' indexes, then the whole right side, then stores. `compound_once.rs::a_compound_assignment_evaluates_its_place_once_on_every_backend`, `invariants.rs::an_index_with_a_call_runs_once`.
- **EV4** `and` and `or` evaluate the right side only when needed. Probe.
- **EV5** `match` evaluates the scrutinee once, then tries the arms in order; a guard runs only when its pattern matched. Probe.
- **EV6** A block's value is its last expression. A `return`, `break` or tail value is computed before the `defer`s run (D1). Probe.
- **EV7** A list pattern (`[]`, `[a, b]`, `[x, ..r]`, `[a, .., z]`) matches a `List[T]` only (a `FixList`, `Array` or `Bytes` is `E0412`). Its length is tested first (`==` without `..`, `>=` with it), so reading the elements never traps; `..` is written at most once (`E0109`). `..r` binds a copy of the elements between, built after the other sub-patterns matched; it is an allocation, so `!noalloc` refuses it (`E0511`). A `match` is exhaustive over lists of every length (`E0430` names a missing one, such as `[false, .., true]`), and a `let` whose list pattern can fail is `E0431`. `list_pattern.rs`, `exhaust_oracle.rs`.

## 3. Numbers

- **N1** `Int` is 64-bit two's complement; `I8..I64`, `U8..U64` are fixed width. `+ - * **`, unary `-` and `abs` **trap** when the result does not fit the type, in every build. `wrap_add`, `wrap_sub`, `wrap_mul` wrap. `int_limits.rs::the_limits_are_the_same_on_every_backend`, `diff.rs::every_kind_of_trap_says_the_same_words_on_every_backend`.
- **N2** `/` truncates toward zero and `%` has the dividend's sign; `div_euclid`, `rem_euclid` round down. Division or remainder by zero traps. `MIN / -1` traps; `MIN % -1` is 0. `diff.rs::the_least_int_remainder_minus_one_is_zero_on_every_backend`.
- **N3** A shift count outside `0..63` (the width of the type) traps. A left shift drops the bits it pushes out without a trap (`3 << 63` is `MIN`, a `U8` 200 `<< 1` is 144); `>>` of a signed number is arithmetic. `bounds.rs::a_shift_traps_from_the_width_of_its_type_on`, `diff.rs::every_kind_of_trap_says_the_same_words_on_every_backend`.
- **N4** `Int ** Int` with a negative exponent traps. `-2 ** 2` is `-4`; `**` associates to the right. Probe.
- **N5** No implicit conversion between numeric types; a literal takes the type wanted of it. `x.to[T]()` traps when the value does not fit; float to integer truncates first, and NaN and the infinities trap. `try_to[T]()` gives `none` instead. `diff.rs::a_float_at_the_bound_of_an_integer_type_converts_or_traps_alike_on_every_backend`, `diag/e0400_conversions.sq`.
- **N6** `Float` is IEEE binary64, `F32` binary32; neither traps (`1.0/0.0` is `inf`, `x % 0.0` is NaN). `%` is C's `fmod`. A program cannot see the sign or payload of a NaN. `float_order.rs::the_interpreter_reads_one_nan_and_orders_floats`, `f32.rs::the_properties_hold`.
- **N7** `== != < <= > >=` between two floats are IEEE (NaN is unequal to itself and unordered, `-0.0 == 0.0`). `==` of tuples, structs and lists, and `contains`, compare floats that way too. **Ordering** of tuples, structs, enums and lists (`<` and the rest), sorting, `min`/`max` of a list and the keys of `Map` and `Set` use the total order `-inf < .. < -0.0 < 0.0 < .. < inf < NaN`: so `(-0.0, 1) < (0.0, 1)` is true although the two are `==`, and `-0.0` and `0.0` are two keys while a NaN key is found again. `float_order.rs::the_interpreter_reads_one_nan_and_orders_floats`, `map_order.rs::order_and_equality_on_the_interpreter`.
- **N8** A float prints as the shortest text that reads back to it: with a `.0` when whole (`1000000000000000.0`), in exponent form from `1e16` up and below `1e-4` (`1e16`, `1e-5`). `floattext.rs::float_text_agrees_with_the_dragon_reference_on_the_interpreter`; the thresholds are a probe.
- **N9** The floating-point environment is the default whenever Siqod code runs, also after a foreign call. `fenv.rs::the_math_library_changes_the_rounding_mode_and_the_program_does_not_see_it`.

## 4. Text

- **T1** A `Str` is immutable, valid UTF-8. No operation makes one that is not: invalid input is an error (`fs.read_text`, a socket's `read`: `NotUtf8`) or is read as Latin-1 (arguments, environment, standard input). `trust.rs::a_file_that_is_not_utf8_is_an_error_not_a_str`, `trust.rs::what_a_connection_sends_is_text_whatever_the_bytes`, `trust.rs::a_command_line_argument_that_is_not_utf8_is_latin_1`.
- **T2** `len`, `s[i]`, `s[a..b]` and `find` count characters (Unicode scalar values), not bytes; `s[i]` walks the text. `diff.rs::a_text_index_is_a_character_on_every_backend`.
- **T3** `Char.from_code(n)` of a number that is no scalar value (negative, a surrogate, above `0x10FFFF`) is U+FFFD; `Char.try_from_code` is `none`. Probe.
- **T4** Text compares and sorts by code point. `upper`, `lower`, `trim` act on ASCII. Probe.
- **T5** `"{x}"` writes `x.show()`. An `Opt` or `Res` cannot be interpolated or printed directly (`E0482`); write `.show()`. Probe.

## 5. Errors and traps

- **E1** A failure a program handles is a value, `Res[T,E]` or `Opt[T]`. There are no exceptions. `e?` returns `none` or `err` from the function at once; the error converts to the function's error type by a one-variant wrapper, `From`, or to `Str` by `show`. `run.rs::errors_and_question_mark`, `diag/e0432_try.sq`.
- **E2** A `Res` that is thrown away is a compile error (`E0437`), also inside a list, tuple or struct; `let _ =` discards it. `discard.rs::a_res_inside_a_discarded_value_is_reported`.
- **E3** A **trap** is a failed check: an index or slice out of bounds, a missing key in `m[k]`, overflow, division by zero, a failed `to`, `unwrap`/`expect` on nothing, `panic`, `assert`, `todo`, `unreachable`, a broken contract, stack overflow, out of memory, deadlock. It writes `error: <message>` to standard error and ends the program with status 101. It **runs no `defer` and no `with` end**, also when a supervised scope contains it, and cannot be caught otherwise (K7). `diff.rs::every_kind_of_trap_says_the_same_words_on_every_backend`, `with_named.rs::a_trap_inside_the_block_ends_the_program_before_the_cleanup`; the supervised case is a probe.
- **E4** `proc.exit(n)` ends at once with status `n` and runs no `defer` or `with` end. `main` returning `err(e)` writes `error: {e}` and exits 1; a `main` returning an `Int` exits with it; otherwise the status is 0. `lost_err.rs::the_result_of_main`.
- **E5** Recursion depth is limited and ends in the trap `stack overflow: recursion too deep`. **A tail call is a call**: it takes a level of recursion like any other, on every back end, and no document or program may rely on it becoming a loop. 10,000 levels of a function that does little run on every back end; past that a program may trap, on one back end earlier than on another (`siq run` stops at 12,000). Deeper work is a loop, or a list used as a stack. Why this rule: a trap prints one line for each call that is active, which a call turned into a loop would lose; and one back end that went deeper than the rule promises would only move the trap to another. `diff.rs::a_recursion_ten_thousand_deep_runs_on_every_backend_and_a_runaway_one_traps_alike`.
- **E6** `requires` is tested on entry, `ensures` on every normal way out, after the `defer`s; a parameter named in `ensures` has its value at that moment, not at entry. A struct `invariant` holds after the literal and after every statement or call that changes a field it reads; inside a function that takes the struct as `mut` it is tested when the function leaves and before the value is used as a whole. An invariant must be pure (`E0442`), and what it performs all the same is charged to every function that builds the struct, `T.checked{..}` included, as a call written there would be (`E0440`). A contract proved at compile time has no test; no build mode removes the others. `contracts.rs::a_proved_contract_has_no_test_in_the_code_and_the_program_prints_the_same`, `invariants.rs::a_method_with_mut_self_may_break_the_invariant_until_it_returns`, `diag/e0440_impure_invariant.sq`; the order after `defer` is a probe. `T.checked{..}` builds the literal of a struct that has an `invariant` (else `E0546`) and answers `Res[T,Str]`: the invariants are tested in order in every build and `err` holds `invariant #n of `T`` of the first that fails, instead of a trap; the value is only reachable as `ok`, so nothing is assumed from it outside. `invariants.rs::checked_answers_with_a_res_instead_of_a_trap`.
- **E7** `!nopanic` on a function means the checker found no failing check it can reach (index, arithmetic, `unwrap`, `panic`, contracts): `E0512`. It does **not** exclude stack overflow from recursion or running out of memory. A constant it reads was computed by the check (M3); one the check could not compute to its end counts as one that may fail. `invariants.rs::nopanic_refuses_a_change_that_is_not_proved`, `consts.rs::a_nopanic_function_reads_only_constants_that_are_known`.
- **E8** `json.decode_strict[T]` is `decode` that also refuses input saying more than `T`: a member that no field of a struct or of a named variant has, and a key an object has twice (at any depth, keys compared after their escapes), are `Shape` errors naming the path. `decode` skips the first and takes one of the repeated. `json_strict.rs`.

## 6. Cleanup: `defer`, `with`, release

- **D1** `defer s` runs `s` when the enclosing block is left (end, `return`, `?`, `break`, `continue`), in reverse order of the `defer`s reached. It reads variables as they are then. A loop body runs its `defer`s each turn. `run.rs::loop_break_value_and_defer`, `lower_ssa.rs::defers_lowered_at_several_exits`.
- **D2** Nothing in a `defer` leaves it another way: `?` (`E0432`), and `return`, `break` and `continue` that would leave the `defer` (`E0206`), are refused, since they would replace the way out that is pending and lose its error. A loop or a closure written inside the `defer` has its own `break`, `continue` and `return`. `diag/e0206_defer.sq`.
- **D3** `with v { .. }` is `var w = v; defer w.exit(); ..`: `exit` works on a copy of `v`, scopes leave innermost first, and `with t = v` names that copy `t`. The effects of `exit` are the caller's. Where the type writes `exit_err`, which may have only the effects of its `exit` (`E0524`), it runs before `exit` when the value that leaves the block (`return`, `?`, `break`, the block's own) is an `err`, and on a cancel. `with_close.rs::exit_err_runs_only_when_the_block_fails`. `with_named.rs::the_effects_of_the_cleanup_belong_to_the_caller`, `with_close.rs::a_failed_close_at_the_end_of_with_is_not_lost`.
- **D4** There are no user destructors. Memory is released by reference counting, at a time a program cannot observe; files and connections are closed by `close`, `with` or `defer`. A cycle made through `Shared` is never freed (`--check-leaks` reports it). Probe.
- **D5** Releasing and sharing very deep values uses a bounded stack. `deep_drop.rs::a_million_links_drop_on_a_bounded_stack`.

## 7. Closures

- **C1** A closure that is kept (bound by `let`, stored, returned, spawned) holds copies taken when it was made; changing a captured `var` in it is `E0483`. `rc.rs::closures_capture_by_value`, `diag/e0483_closure_capture.sq`.
- **C2** A closure literal given directly to a parameter the callee only calls may change outer `var`s; the changes are there when the call returns. The receiver and other arguments of that call must not name the variable (`E0484`). `diag/e0484_closure_shared.sq`, `lib/closure_mut.sq`.
- **C3** `_` inside a call argument makes that argument a closure; each `_` is the next parameter. `hof.rs::the_interpreter_prints_the_recorded_lines`.
- **C4** A closure parameter is read-only unless its type says `mut` or `own`, with the meaning of V3. `lib/closure_own.sq`, `diag/e0405_e0450_closure_own.sq`.

## 8. Traits and method resolution

- **TR1** Generic code is monomorphized; `dyn Trait` dispatches at run time over the types converted with `.to[dyn Trait]()`. There is no implicit conversion to `dyn`. `dyn_trait.rs::dyn_programs_print_the_same_on_every_backend`.
- **TR2** A method name that the type and a trait, or two traits, both supply is ambiguous (`E0429`); write `Trait.name(x)` or `Type.name(x)`. The order of `use` lines and declarations never picks one. `same_name.rs::the_order_of_use_lines_does_not_pick`, `diag/e0429_two_methods.sq`.
- **TR3** TR2 holds for a **library** type too: where a trait of the program (or of a package) gives `List[Int]` a `len`, `xs.len()` is `E0429`, and `List.len(xs)` and `A.len(xs)` say which. Code bounded by the trait calls the trait's; the library's own code never sees the program's `impl`. `same_name.rs::a_trait_method_named_like_one_of_a_library_type_is_told_at_the_call`.
- **TR4** A default method of a trait is used unless the `impl` overrides it. Probe.
- **TR5** An `impl` needs its trait or its type (for operators, an operand) to be of the writing package (`E0423`), so no package changes what another does. `diag/e0423_orphan.sq`, `same_name.rs::a_root_impl_does_not_change_what_the_dependency_calls`.
- **TR6** Operators, interpolation, ordering and hashing are calls of the prelude's traits. An `impl` may not add effects the trait does not declare (`E0524`). `diag/e0524_impl_effect.sq`.
- **TR7** `requires`/`ensures` of a trait method bind every implementation; an implementation may add `ensures`, not `requires` (`E0541`). `trait_contracts.rs::a_contract_of_a_trait_method_holds_for_direct_generic_and_dyn_calls`.

## 9. Modules and constants

- **M1** A file is a module. Names are private to their module unless `pub` (`E0211`); struct fields are public unless `priv` (`E0216`). Import cycles are refused (`E0213`). `package.rs::import_cycles_are_rejected`, `package.rs::private_fields_stay_in_their_module`.
- **M2** Top-level statements are the body of `main`; their bindings are its locals. There are no global variables and no module initialisation order. Probe.
- **M3** A `const` initialiser must be pure (`E0442`); one that reaches `panic`, `unwrap` or `assert` is refused as impure. Without `comptime` it is evaluated **at run time where it is used**, but the check computes it first, read or not: one that traps (`1/0`, an index, overflow) or depends on itself is `E0444` at its declaration. One that takes more than 2,000,000 steps or 1,000 nested calls is left to run time, and a `!nopanic` function may not read it (`E0512`). `comptime` evaluates while compiling; a failure there is `E0444`. `consts.rs::a_constant_that_panics_is_reported_whether_it_is_read_or_not`, `consts.rs::a_constant_that_depends_on_itself_is_reported_once`, `diag/e0442_e0443_pure.sq`.

## 10. Effects and authority

- **FX1** The effects are `stdio fs net env env:args proc time rand async unsafe ffi panic` and the device effects (`ui`, `audio`, `gpu`, `web`, ..). `!io` is `stdio fs net env proc time rand`; it does not include `async`, `unsafe` or `ffi`. `env` covers `env:args`. `effect_ceiling.rs::waiting_for_tasks_is_an_effect_that_a_ceiling_names`, `effect_ceiling.rs::reading_the_arguments_is_the_effect_env_args`.
- **FX2** A `pub` function declares what it performs (`E0440`); a written list on a private one binds it too; `main` and private functions without a list are inferred. `!panic` is inferred and never required. A function that lists no effect can still cause one by calling a closure it was handed, directly or inside a value (FX3). `effect_positions.rs::no_place_runs_an_effect_it_is_not_charged_with`.
- **FX3** A closure's effects are charged where the closure is written, or carried by a function type that lists them (`E0488`), not to whoever receives and calls it. So a function that takes a closure and lists no effect may perform what the caller handed it. Effect variables (`!e`) state this in signatures. `effect_values.rs::a_value_that_goes_past_a_listed_type_is_refused`.
- **FX4** `with fs = fake { .. }` (also `net`, `time`, `rand`, `io`, `web`) replaces an effect inside the block; code that reaches the real primitive is still charged: by name, through a trait, or by a function value. The type of a value does not say which function it is, so when any function value of the program reaches a primitive of an effect that the replacement does not answer, no block answers a call that runs a function value with that effect. It is a test tool, not a confinement boundary (O6). `with_handlers.rs::a_raw_primitive_is_not_answered_by_the_fake`, `with_handlers.rs::a_closure_made_elsewhere_that_reaches_a_raw_primitive_is_not_answered_by_the_fake`.
- **FX5** A dependency performs only what `[deps]` grants (`E0214`), and the root's `[caps] allow` bounds all. `siq run --ceiling LIST` refuses a program whose inferred effects are not all listed, before it runs, and `siq test --ceiling LIST` its test blocks; every other command, `siq build` among them, refuses the option, since it holds nothing to it. Both are static checks of source, not an operating system boundary. `ceiling.rs::hidden_effects_of_a_dependency_are_refused`, `effect_ceiling.rs::the_adversarial_corpus_is_refused_under_a_narrow_ceiling`, `effect_ceiling.rs::a_ceiling_is_never_taken_and_not_held`.
- **FX6** `dbg(x)` writes `file:line: x = value` to standard error and is charged no effect: it changes nothing of the program, and the code it becomes is a write that no pass merges, moves or remembers. A `Secret` is shown masked. `siq build` refuses it outside test blocks without `--allow-dbg`, `siq pkg publish` always. `dbg.rs::publishing_refuses_a_package_that_calls_dbg`. `dbg.rs::run_prints_the_line_the_expression_and_the_value`, `dbg.rs::a_native_build_needs_allow_dbg_and_then_prints_the_same`.

## 11. Tasks and cancellation

- **K1** A task belongs to a scope (`task.scope`), which returns only when its tasks ended; handles and the scope cannot leave it (`E0540`). `task.start` and `spawn_thread` are outside this. `task_scope.rs::what_belongs_to_a_scope_cannot_leave_it`, `followed_calls.rs`.
- **K2** Plain tasks run on one thread in a fixed order: a task starts when the running one waits, ready tasks in spawn order, timers by time. Tasks that keep making each other ready do not hold back a due timer or a ready socket: those are looked at between rounds, at most once a millisecond of real time (in the simulation, when nothing is ready). `task.pool(n)`/`SIQ_THREADS=n` removes the order. `task.rs::channels_and_turns`, `yield_timers.rs::a_yield_lets_due_timers_run`, `yield_timers.rs::busy_tasks_keep_no_timer_or_socket_waiting`.
- **K3** Only `Send` values cross tasks (`E0466`): plain values, `Shared`, `Atomic`; not `Ptr` or what holds one. Safe code has no data race. The check follows function values, `mut` parameters and `dyn` or trait calls (every impl counts), not what a `Shared` or `Channel` gives back. `send_closures.rs::a_closure_that_is_not_send_is_followed_through_values_and_functions`, `followed_calls.rs`.
- **K4** A `Shared` closure (`update`, `read`, `lock`) holds the value's lock and must not wait (`E0465`); taking the lock again inside it is the trap `deadlock`, on the interpreter and natively. Natively threads that each hold a `Shared` the next one takes, in a circle of any length, are the trap `deadlock` too. When every task waits, the program traps with `deadlock`, and `siq run` and `siq test` add a line `waiting: task N at FILE:L:C` for each. So does a job pool whose running threads all wait in `join` for jobs of the pool, and a job that closes its pool. Not found: a wait beside a timer or a socket, a loop of `yield` (`--timeout`, on the interpreter, says where the tasks wait then); natively a closure that holds a `Shared` while it waits for a thread that takes it (`join`, an `Atomic`), and a captured `var` of a function that waits in such a circle; jobs of a pool that wait for each other when its last other thread ends after they began to wait. `task.rs::deadlocks_and_failures_are_reported`, `test_limit_waits.rs::a_deadlock_names_every_waiting_task`, `job_pool.rs::a_pool_whose_threads_wait_for_its_own_jobs_is_a_deadlock`, `shared_locks.rs`.
- **K5** `h.cancel()` stops a task where it waits. Its `defer`s and `with` ends that do not wait run; one that would wait is skipped (`W0026`), except that the `exit_err` of a type that has one still runs (D3). A task that never waits is not cut. `cancel.rs::a_cancelled_task_runs_the_defers_that_cannot_wait`, `diag/w0026_skipped_defer.sq`.
- **K6** A task's `err` result that nobody takes traps at the end of its scope (or of the program) unless detached or the scope itself answers `err`. `lost_err.rs::an_err_nobody_took_fails_the_end_of_the_program`, `diag/w0023_lost_task_err.sq`.
- **K7** A trap in any task ends the whole program. `task.supervise` contains a child's trap as a value on the interpreter and, with `--contain-traps`, natively on x86-64 Windows and Linux (`E0526` otherwise); stack overflow, out of memory, deadlock and traps in an in-place change of a `Shared` are never contained. `traps.rs::a_native_build_refuses_supervision_with_a_code`, `traps.rs::supervised_failures_are_values_under_the_simulation`, `contain.rs::what_always_ends_the_program_still_ends_it`.
- **K8** `par_map`, `par_filter`, `par_reduce` and the `parallel_*` loops cut work by size, not by thread count, so results do not depend on the number of threads. `par.rs::the_loops_give_the_same_lines_natively_for_every_number_of_threads`.

## 12. Unsafe, foreign code and what memory safety rests on

- **U1** Raw memory (`Ptr`, `asm`, volatile) needs `unsafe { }` or an `!unsafe` function, and the effect shows in every `pub` signature above it; `extern` calls also need `!ffi`. `diag/e0441_unsafe.sq`, `volatile.rs::volatile_accesses_are_unsafe_effects`.
- **U2** Inside unsafe code the program must keep the rules itself. A read or write out of range and a use after `free` trap on the interpreter and are **undefined in a native build** (but see U4). `std.rs::raw_memory_errors_trap`. A wrong `extern` declaration or `asm` is undefined too.
- **U2b** Text crosses to C whole or not at all: `s.to_c()` and `s.to_utf16_c()` trap on a NUL inside the text, where C would end it, and `Str.from_c(p)` traps on bytes that are not UTF-8, on the interpreter and natively. `Bytes.to_c`, `Bytes.from_c` and `Bytes.text_lossy` are the ways to say otherwise. A name with a NUL in it names nothing, and no call acts on the part before the NUL: every function of `std.fs` and `mmap.map` answers `Other(path, "the name holds a NUL")` (`fs.exists`: false; `fs.memory()` the same), `env.get`, `Lib.symbol` `none`, `ffi.open`, `std.proc`, `net.resolve`, `net.connect`, `net.listen` an error, and `@link` and `@symbol` refuse it (`E0477`). `c_text.rs`, `nul_names.rs`.
- **U3** Safe code (no `!unsafe`, no `!ffi`) is meant to have no undefined behaviour. That claim rests on the parts below. Each is trusted, not proved.

| Part | What its users rely on | Established in | Checked by |
|---|---|---|---|
| Reference counts, moves | a value is released exactly once, after its last use | `rc.sq` (`insert`, `builtin_consumes`, `borrowed_loads`), `ownership.sq` (`check`) | `rc.rs::unused_values_and_tuples_are_released`, `--check-leaks`, `verify.rs::broken_sir_is_caught` |
| In-place change | a value is changed in place only when it has one owner | `rc.sq`, the runtime's uniqueness test | `rc.rs::a_helper_that_changes_a_copy_leaves_every_other_holder_as_it_was`, `siq run --always-copy` in `fuzz_diff.rs` |
| Bounds and overflow checks | a check is removed only when proved redundant | inserted by `lower.sq` (`check_index`) and the code generators, removed by the optimizer (`opt*.sq`) and the prover (`contracts.sq`) | `opt.rs::folding_never_removes_a_trap`, `contracts.rs`, `diff.rs` |
| `Ptr`, `asm`, volatile | the pointer is valid and in range, the text of `asm` is right | the writer of the unsafe code (U2); checks in `interp.sq`, natively only with `--check-ptr` (U4) | `std.rs::raw_memory_errors_trap` (interpreter), `check_ptr.rs` |
| `Shared` | the value is moved in and out under the lock; the caller keeps no unshared reference to what it put in | `compiler/std/core.sq` (`Shared`), `rc.sq` | `contain.rs::the_supervised_rows_say_what_the_interpreter_says`, `send_closures.rs`; no test isolates the invariant |
| `Atomic` | sequentially consistent | the code generators | `litmus.rs::an_atomic_litmus_test_never_shows_a_forbidden_outcome` |
| `Send` | no unshared mutable object is reachable from two threads | `ownership.sq` (`check`), the share functions of `codegen.sq` (`share_label`) | `send_closures.rs`, `diag/e0466_send_depth.sq` |
| Views and words of `Buf`, `Bytes` | a view or bulk copy stays inside the buffer | `compiler/std`, `interp.sq`, the code generators | `bytebuf.rs::the_blocks_hold`, `inplace_fields.rs::a_write_out_of_range_traps_with_the_message_of_the_index` |
| `task.sys_*`, scheduler | a box sent to another thread is not used by the sender | `compiler/std/task.sq`, `coro.sq`, `rc.sq` | `spawn_thread.rs::the_result_is_given_once`, `job_pool.rs`; no test isolates the invariant |
| `std.ffi`, `extern` in `std` | each wrapper is safe for every argument | the module that declares it | `externs.rs` (effects only), `ffi_open.rs`; wrappers: none in general |
| Library primitives | user code cannot name an internal primitive without `!unsafe` | `core_cap.sq`, `primitives.table` | `primitives.rs::internal_primitives_are_not_reachable_from_user_code` |
| The compiler itself | the code it emits means what this document says | `selfhost/src` | `diff.rs`, `regcheck.rs::corpus_has_no_findings`, `docs/verification.md` |

`Ref`, `Weak`, `Arena` and `Pool` are reserved names with no values, so nothing rests on them. Still open from 9.146: a script that lists every `!unsafe` function of `compiler/std` and fails when one has no entry.

- **U4** `siq build --check-ptr` and `siq test --native --check-ptr` (x86-64 Windows and Linux) check the raw pointers of a native build: a read or write through an address below 65536, of a freed block, or past the end of (or just before) a block of `Ptr.alloc` or `Str.to_c`, a free of anything but the start of such a block, and a second free, all trap (status 101). What C code and `asm` do is not looked at, and other memory the runtime did not give is let through: the check finds errors, it is not a proof that there are none (an address far enough past a block may be another block's). A freed block is kept until those kept take 256 MiB. Under `test --native` the native trap is the test's result, and a `prop`, `fuzz` or `@snapshot` test runs on the interpreter as before. Refused with `--check-leaks`, `--sim` and interrupt handlers. A build without the flag is the same bytes as if the flag did not exist. `check_ptr.rs`.

## 13. Open points

What is still open, and what was. The identifiers stay.

- **O6** `with` replacement (FX4) and `--ceiling` are static checks of source, not a confinement boundary. The gaps known when this was written are closed, for function values too and in both checkers; do not rely on them to confine code you do not trust.
- **O11** No rule fixes the point where memory runs out, or the exact recursion depth past the 10,000 of E5. Undefined by design: U2.

Settled:

| | Was | Now |
|---|---|---|
| **O1** | tail calls: one text excepted them from the recursion limit, the back ends differ in depth | E5: a tail call is a call |
| **O2** | `return`, `break`, `continue` in a `defer` could lose an error | D2: refused |
| **O3** | a method name with two answers for a library type | TR3: `E0429` |
| **O4** | `!nopanic` did not look at the constants a function reads | E7, M3 |
| **O5** | a constant that traps or depends on itself passed the check | M3: `E0444` |
| **O7** | `spec/core.md` had another list for `!io` | corrected: FX1 |
| **O8** | `docs/design.md` said there is no `Float ** Float` | corrected: there is |
| **O9** | `docs/design.md` 5 said a panic ends the current task | corrected: K7 |
| **O10** | `docs/design.md` 3.1 said a socket's bytes are read as Latin-1 | corrected: T1 |
| **O12** | `docs/design.md` 5 said the `Int` of `main` is no exit status | corrected: E4 |
| **O13** | `!nopanic` was described as "cannot stop the program" | corrected: E7 |
| **O14** | stale text in `docs/design.md` on `Shared.lock`, `checked_add` and the index of a `mut` argument | corrected; the index may be evaluated twice, which cannot be seen, as a call there is `E0451` (EV3 is about assignments) |
