# Register explorer

The chips are controlled by their registers: bytes at fixed addresses whose bits switch things on and off. Choose a
register, click its bits, and see the value and the line of Rust that writes it. The registers and their bits come
from the SDK's own sources, so this page is always as the SDK names them.

![Click the bits of a register](tool:registers)

## Reading the bits

Bit 7 is on the left, as in a byte written in binary (`%00011011`). A name that covers several bits is a field:
`YSCROLL` in [`vic::CONTROL1`] is bits 0 to 2, a number from 0 to 7. Bits without a name are written with
`from_bits_retain`.

Some registers mean something else when read: [`vic::IRQ_STATUS`] tells which interrupts happened, and writing a 1
clears one; the CIAs' interrupt register tells what happened and clears it by being read. The SID's registers can
only be written. Each register's page in the API says what reading and writing do.

While raster interrupts run, change `$D011` with [`irq::modify_control1`]
([interrupts](../interrupts.md#the-rules-for-handlers)).
