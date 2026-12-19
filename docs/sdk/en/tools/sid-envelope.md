# The SID's envelope

How a note gets loud and fades again is its **envelope**: attack, decay, sustain and release, four numbers from 0
to 15 for each voice. Move them, and see the curve and how long it takes.

![The envelope of a note](tool:sid-envelope)

## How the SID makes it

Each voice has a counter from 0 to 255: the note's loudness. While the gate is on (the note is held), the counter
climbs to 255 in the attack's time, then falls to the sustain level (sustain × 17) in the decay's time and stays
there. When the gate goes off, it falls to 0 in the release's time ([the machine](../machine.md#the-sid-sound)).

Going up is a straight line. Going down, the SID slows the counter at levels 93, 54, 26, 14 and 6, by 2, 4, 8, 16 and
30 times: six straight pieces that sound like a natural fade. That is why a long release seems to go on for ever
at the end. These numbers were measured on the chip by reSID's author, and VICE uses them; the curve here comes from
the same numbers.

The times in the data sheet are for the whole way: attack from 0 to 255, decay and release from 255 to 0. A decay
that stops at a sustain level is shorter.

## In a program

[`sid::set_envelope`] sets a voice's envelope for your own notes; [`Instrument::envelope`] makes one for the tunes
and effects of [`sound`] ([sound and music](../sound.md)).
