# The 16 colours

The C64 has 16 colours, and every one has a number from 0 to 15. Choose the border, the background and the text,
and see how they look together; the code below the colours does the same on the C64.

![Choose colours for border, background and text](tool:colors)

## Good to know

- **Four bits a colour.** The VIC keeps a colour in 4 bits: the border in [`vic::BORDER`] (`$D020`), the background
  in [`vic::BACKGROUND0`] (`$D021`), and each character's own colour in the colour RAM at `$D800`
  ([the machine](../machine.md#16-colours)). [`Color`] names them.
- **On a television** colours bleed into each other, and some pairs that look fine here are hard to read there:
  the page warns when text and background are too close in brightness. Light blue on blue, the C64's own
  start, is easy to read because their brightness differs, not their hue.
- **These are VICE's colours.** Real C64s differ a little from machine to machine, and from television to
  television; there is no single right RGB value. The SDK's pictures are taken with VICE's palette.
