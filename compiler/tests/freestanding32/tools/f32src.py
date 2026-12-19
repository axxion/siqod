"""The assembly of the soft F32 helpers. Arguments a0, a1 (binary32 bit patterns), a result in a0; every register but sp, ra and the saved ones is free."""

PACK = """
# a2 = sign (bit 31 only), a3 = exponent field minus one (signed), a4 = 31-bit significand with the hidden bit at bit 30 and a sticky bit at bit 0 -> a0
pack:
sltiu t0, a3, 253
bnez t0, p_round
bltz a3, p_tiny
addi t0, a3, -253
bnez t0, p_ovf
addi t0, a4, 64
bltz t0, p_ovf
j p_round
p_tiny:
sub t0, x0, a3
addi t1, x0, 32
bgeu t0, t1, p_tbig
sub t1, t1, t0
sll t1, a4, t1
sltu t1, x0, t1
srl a4, a4, t0
or a4, a4, t1
j p_tdone
p_tbig:
sltu a4, x0, a4
p_tdone:
addi a3, x0, 0
p_round:
andi t0, a4, 127
addi a4, a4, 64
srli a4, a4, 7
xori t0, t0, 64
sltiu t0, t0, 1
xori t0, t0, -1
and a4, a4, t0
bnez a4, p_put
addi a3, x0, 0
p_put:
slli a3, a3, 23
add a0, a3, a4
or a0, a0, a2
ret
p_ovf:
lui a0, 522240
or a0, a0, a2
ret
"""

ADD = """
fsub:
lui t0, 524288
xor a1, a1, t0
fadd:
slli t1, a0, 1
slli t2, a1, 1
lui t3, 1044480
bgeu t1, t3, a_spec
bgeu t2, t3, a_spec
bgeu t1, t2, a_noswap
mv t4, a0
mv a0, a1
mv a1, t4
mv t4, t1
mv t1, t2
mv t2, t4
a_noswap:
lui t0, 524288
and a2, a0, t0
xor a3, a0, a1
srli t3, t1, 24
srli t4, t2, 24
slli a4, a0, 9
srli a4, a4, 9
slli a5, a1, 9
srli a5, a5, 9
sltu t5, x0, t3
slli t5, t5, 23
or a4, a4, t5
sltiu t5, t3, 1
or t3, t3, t5
sltu t5, x0, t4
slli t5, t5, 23
or a5, a5, t5
sltiu t5, t4, 1
or t4, t4, t5
slli a4, a4, 7
slli a5, a5, 7
sub t5, t3, t4
beqz t5, a_aligned
addi t6, x0, 32
bgeu t5, t6, a_big
sub t6, t6, t5
sll t6, a5, t6
sltu t6, x0, t6
srl a5, a5, t5
or a5, a5, t6
j a_aligned
a_big:
sltu a5, x0, a5
a_aligned:
bltz a3, a_sub
add a4, a4, a5
bgez a4, a_nocarry
andi t5, a4, 1
srli a4, a4, 1
or a4, a4, t5
addi t3, t3, 1
a_nocarry:
addi a3, t3, -1
j pack
a_sub:
sub a4, a4, a5
beqz a4, a_zero
slli t5, a4, 1
bltz t5, a_normed
a_norm:
slli a4, a4, 1
addi t3, t3, -1
slli t5, a4, 1
bgez t5, a_norm
a_normed:
addi a3, t3, -1
j pack
a_zero:
addi a0, x0, 0
ret
a_spec:
bltu t3, t1, a_nan
bltu t3, t2, a_nan
bne t1, t3, a_retb
bne t2, t3, a_reta
bne a0, a1, a_nan
a_reta:
ret
a_retb:
mv a0, a1
ret
a_nan:
lui a0, 523264
ret
"""

UNPACK_A = """
srli t4, t1, 24
slli a4, a0, 9
srli a4, a4, 9
lui t6, 2048
bnez t4, %(p)sah
addi t4, x0, 1
%(p)sal:
slli a4, a4, 1
addi t4, t4, -1
and t0, a4, t6
beqz t0, %(p)sal
j %(p)sad
%(p)sah:
or a4, a4, t6
%(p)sad:
"""

UNPACK_B = """
srli t5, t2, 24
slli a5, a1, 9
srli a5, a5, 9
bnez t5, %(p)sbh
addi t5, x0, 1
%(p)sbl:
slli a5, a5, 1
addi t5, t5, -1
and t0, a5, t6
beqz t0, %(p)sbl
j %(p)sbd
%(p)sbh:
or a5, a5, t6
%(p)sbd:
"""

MUL = """
fmul:
xor a2, a0, a1
lui t0, 524288
and a2, a2, t0
slli t1, a0, 1
slli t2, a1, 1
lui t3, 1044480
bgeu t1, t3, m_spec
bgeu t2, t3, m_spec
beqz t1, m_zero
beqz t2, m_zero
""" + UNPACK_A % {'p': 'm_'} + UNPACK_B % {'p': 'm_'} + """
slli a4, a4, 8
slli a5, a5, 8
mulhu t0, a4, a5
mul t1, a4, a5
sltu t1, x0, t1
or t0, t0, t1
add a3, t4, t5
addi a3, a3, -128
bgez t0, m_norm
andi t1, t0, 1
srli t0, t0, 1
or t0, t0, t1
addi a3, a3, 1
m_norm:
mv a4, t0
j pack
m_spec:
bltu t3, t1, m_nan
bltu t3, t2, m_nan
beqz t1, m_nan
beqz t2, m_nan
lui a0, 522240
or a0, a0, a2
ret
m_zero:
mv a0, a2
ret
m_nan:
lui a0, 523264
ret
"""

DIV = """
fdiv:
xor a2, a0, a1
lui t0, 524288
and a2, a2, t0
slli t1, a0, 1
slli t2, a1, 1
lui t3, 1044480
bgeu t1, t3, d_spa
bgeu t2, t3, d_spb
beqz t2, d_bz
beqz t1, d_zero
""" + UNPACK_A % {'p': 'd_'} + UNPACK_B % {'p': 'd_'} + """
bgeu a4, a5, d_ok
slli a4, a4, 1
addi t4, t4, -1
d_ok:
sub a3, t4, t5
addi a3, a3, 126
sub a4, a4, a5
addi t0, x0, 1
slli a4, a4, 8
divu t1, a4, a5
remu a4, a4, a5
slli t0, t0, 8
or t0, t0, t1
slli a4, a4, 8
divu t1, a4, a5
remu a4, a4, a5
slli t0, t0, 8
or t0, t0, t1
slli a4, a4, 8
divu t1, a4, a5
remu a4, a4, a5
slli t0, t0, 8
or t0, t0, t1
slli a4, a4, 6
divu t1, a4, a5
remu a4, a4, a5
slli t0, t0, 6
or t0, t0, t1
sltu t1, x0, a4
or t0, t0, t1
mv a4, t0
j pack
d_spa:
bltu t3, t1, d_nan
bgeu t2, t3, d_nan
lui a0, 522240
or a0, a0, a2
ret
d_spb:
bltu t3, t2, d_nan
mv a0, a2
ret
d_bz:
beqz t1, d_nan
lui a0, 522240
or a0, a0, a2
ret
d_zero:
mv a0, a2
ret
d_nan:
lui a0, 523264
ret
"""

SQRT = """
fsqrt:
slli t1, a0, 1
lui t3, 1044480
bltu t3, t1, s_nan
beqz t1, s_ret
bltz a0, s_nan
beq t1, t3, s_ret
srli t4, t1, 24
slli a4, a0, 9
srli a4, a4, 9
lui t6, 2048
bnez t4, s_h
addi t4, x0, 1
s_l:
slli a4, a4, 1
addi t4, t4, -1
and t0, a4, t6
beqz t0, s_l
j s_d
s_h:
or a4, a4, t6
s_d:
addi a3, t4, -127
andi t0, a3, 1
bnez t0, s_odd
slli a4, a4, 1
addi t1, a3, -24
j s_k
s_odd:
slli a4, a4, 2
addi t1, a3, -25
s_k:
srai t1, t1, 1
addi a3, t1, 138
slli t0, a4, 6
addi t2, x0, 0
addi t5, x0, 0
addi t6, x0, 28
s_loop:
srli t1, t0, 30
slli t2, t2, 2
or t2, t2, t1
slli t0, t0, 2
slli t5, t5, 1
slli t1, t5, 1
ori t1, t1, 1
bltu t2, t1, s_skip
sub t2, t2, t1
ori t5, t5, 1
s_skip:
addi t6, t6, -1
bnez t6, s_loop
slli a4, t5, 3
sltu t1, x0, t2
or a4, a4, t1
addi a2, x0, 0
j pack
s_ret:
ret
s_nan:
lui a0, 523264
ret
"""

CMP = """
fcmp:
lui t3, 1044480
slli t1, a0, 1
slli t2, a1, 1
bltu t3, t1, c_false
bltu t3, t2, c_false
or t4, t1, t2
beqz t4, c_zero
xor t4, a0, a1
bltz t4, c_sign
beqz a2, c_eq
bgez a0, c_pos
mv t4, a0
mv a0, a1
mv a1, t4
c_pos:
addi t4, a2, -1
bnez t4, c_le
sltu a0, a0, a1
ret
c_le:
sltu a0, a1, a0
xori a0, a0, 1
ret
c_sign:
beqz a2, c_false
srli a0, a0, 31
ret
c_zero:
addi a0, a2, -1
sltu a0, x0, a0
ret
c_eq:
xor t4, a0, a1
sltiu a0, t4, 1
ret
c_false:
addi a0, x0, 0
ret
"""

F2I = """
f2i:
srli t0, a0, 23
andi t0, t0, 255
addi t1, x0, 255
beq t0, t1, f_inv
addi t1, x0, 127
bltu t0, t1, f_zero
addi t0, t0, -127
slli t2, a0, 9
srli t2, t2, 9
lui t3, 2048
or t2, t2, t3
srli t4, a0, 31
addi t1, x0, 63
bge t0, t1, f_big
addi t1, x0, 23
bge t0, t1, f_left
sub t1, t1, t0
srl a0, t2, t1
addi a1, x0, 0
j f_sign
f_left:
addi t1, t0, -23
addi t5, x0, 32
bgeu t1, t5, f_hi
beqz t1, f_l0
sll a0, t2, t1
sub t5, t5, t1
srl a1, t2, t5
j f_sign
f_l0:
mv a0, t2
addi a1, x0, 0
j f_sign
f_hi:
addi t1, t1, -32
sll a1, t2, t1
addi a0, x0, 0
f_sign:
beqz t4, f_ok
sub t5, x0, a0
sltu t6, x0, a0
sub a1, x0, a1
sub a1, a1, t6
mv a0, t5
f_ok:
addi a2, x0, 0
ret
f_big:
lui t1, 913408
bne a0, t1, f_inv
addi a0, x0, 0
lui a1, 524288
addi a2, x0, 0
ret
f_zero:
addi a0, x0, 0
addi a1, x0, 0
addi a2, x0, 0
ret
f_inv:
addi a2, x0, 1
ret
"""

I2F = """
i2f:
srli a2, a1, 31
slli a2, a2, 31
bgez a1, i_pos
sub t0, x0, a0
sltu t1, x0, a0
sub a1, x0, a1
sub a1, a1, t1
mv a0, t0
i_pos:
or t0, a0, a1
beqz t0, i_zero
addi t5, x0, 0
bnez a1, i_hi
mv a1, a0
addi a0, x0, 0
addi t5, x0, 32
i_hi:
mv t0, a1
addi t1, x0, 0
srli t2, t0, 16
sltiu t2, t2, 1
slli t2, t2, 4
sll t0, t0, t2
add t1, t1, t2
srli t2, t0, 24
sltiu t2, t2, 1
slli t2, t2, 3
sll t0, t0, t2
add t1, t1, t2
srli t2, t0, 28
sltiu t2, t2, 1
slli t2, t2, 2
sll t0, t0, t2
add t1, t1, t2
srli t2, t0, 30
sltiu t2, t2, 1
slli t2, t2, 1
sll t0, t0, t2
add t1, t1, t2
srli t2, t0, 31
xori t2, t2, 1
add t1, t1, t2
beqz t1, i_shifted
sll a1, a1, t1
addi t6, x0, 32
sub t6, t6, t1
srl t6, a0, t6
or a1, a1, t6
sll a0, a0, t1
i_shifted:
add t5, t5, t1
srli a4, a1, 1
andi t0, a1, 1
or a4, a4, t0
sltu t0, x0, a0
or a4, a4, t0
addi a3, x0, 189
sub a3, a3, t5
j pack
i_zero:
addi a0, x0, 0
ret
"""

# name -> (text, entries (label -> index in the label table), external labels used)
HELPERS = [
    ('pack', PACK, {'pack': 8}, {}),
    ('add', ADD, {'fsub': 1, 'fadd': 0}, {'pack': 8}),
    ('mul', MUL, {'fmul': 2}, {'pack': 8}),
    ('div', DIV, {'fdiv': 3}, {'pack': 8}),
    ('sqrt', SQRT, {'fsqrt': 4}, {'pack': 8}),
    ('cmp', CMP, {'fcmp': 5}, {}),
    ('f2i', F2I, {'f2i': 6}, {}),
    ('i2f', I2F, {'i2f': 7}, {'pack': 8}),
]
