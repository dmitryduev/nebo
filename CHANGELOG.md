# Changelog

## 0.1.2

- The constellation figures and the two grids no longer vanish by day. Their colours were chosen for a night sky and stayed the same over the blue of a day one, where the figures were blue on blue. Each line now has a night colour and a day colour and moves between them with the twilight, as the sky does. The ecliptic does the same, so that the grids do not swallow it.
- At night the three are clearer and easier to tell apart: the figures a steel blue, the alt-az grid teal, the equatorial grid violet. In a terminal of 256 colours they used to be two greys.

## 0.1.1

- The arrows pan in small steps. A press moves the view a ninety-sixth of its width, where it moved a twelfth, so a held key glides and the sky no longer jumps. With shift, or with `H J K L`, a press is the old stride.
- `nebo update` no longer ends with an error when `NEBO_DISABLE_UPDATE=1` or `NEBO_UNMANAGED_INSTALL` is set in your environment. If one of them is, the update from 0.1.0 to this version is the last to say "its receipt names 0.1.0" and exit 1 although it worked: `nebo --version` says 0.1.1.

## 0.1.0

The first release.
