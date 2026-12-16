# `cap`

Pure, hardware-independent capability engine and security policy checker for SiqodOS:

- `cspace`: Generation-tagged Capability Space (`CSpace`) with unforgeable handles, monotone rights attenuation (`derive`), and ABA-safe revocation.
- `policy`: Lowers Siqod effect lists into an initial `CSpace` while enforcing **Meta's Agents Rule of Two** (refusing simultaneous Private Read + Untrusted Input + Egress/Mutation without explicit out-of-band human approval).

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
