# `hw_model`

Pure, hardware-independent x86-64 device drivers and register state machines behind abstract bus interfaces (`PortIo`, `Mmio32`), verified on the host against mock hardware models:

- `bus`: Abstract `PortIo` and `Mmio32` traits for port-mapped and memory-mapped hardware registers.
- `uart16550`: 16550A COM1 serial port driver (init, DLAB baud divisor, 8N1, FIFO, loopback self-test, bounded TX/RX) with a mock 16550 register machine.
- `pic_apic`: Legacy 8259 PIC ICW1–ICW4 remap & full masking + Local APIC register driver (SVR, EOI, tickless one-shot LVT timer, divide config) with mock PIC and APIC register banks.
- `pci`: PCI Configuration Space Mechanism #1 (`0xCF8`/`0xCFC`) scanner, multi-function enumeration, and 32/64-bit BAR size probing against a mock PCI bus.
- `virtqueue`: VirtIO 1.0 split virtqueue ring (`Descriptor`, `AvailRing`, `UsedRing`) encoded directly over a byte array (`List[U8]`) with scatter-gather chains, mock device consumption, and wrap-around reclamation.
- `virtio_blk`: VirtIO-blk legacy/modern PCI discovery, 16-byte request header codec, 4096-byte legacy Used Ring layout, 3-descriptor read/write chain builders, and in-memory mock VirtIO-blk device verification.
- `virtio_net`: VirtIO-net legacy/modern PCI discovery, BAR0 MAC reading, 10/12-byte header codec, dual RX/TX `SplitVirtqueue` driver model, and loopback mock device verification.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
