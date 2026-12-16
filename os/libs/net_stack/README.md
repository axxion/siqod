# `net_stack`

Pure Siqod user-space TCP/IP network stack (`caps.allow = []`, zero `unsafe`, bounded memory, zero-trap parsers) designed for SiqodOS Ring 3 network services:

- `eth_arp`: Ethernet II frame codec (RFC 894) and ARP packet codec + bounded 64-entry TTL ARP cache (RFC 826).
- `ipv4_icmp`: RFC 1071 Internet Checksum, IPv4 header codec + bounded 4-slot fragment reassembler (RFC 791), and ICMP Echo request/reply (RFC 792).
- `udp_dhcp`: UDP codec with IPv4 pseudo-header checksum (RFC 768) and DHCP client state machine (`Init -> Selecting -> Requesting -> Bound`, RFC 2131).
- `tcp`: Minimal TCP codec & state machine (`Closed/Listen/SynSent/SynReceived/Established/FinWait/CloseWait/LastAck/TimeWait`), fixed 4096-byte window, sequence/ack tracking, and retransmission timer (RFC 9293).
- `sim_wire`: In-memory `VirtualWire` with deterministic packet drop, duplication, and reordering for end-to-end `--sim` protocol tests and fuzz-like parser property tests.
