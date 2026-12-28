---
name: CleanSweep
description: Shelf labels in one colour. Black with white highlights, and the opposite in light mode.
colors:
  dark-ground: "oklch(0 0 0)"
  dark-label: "oklch(0.2 0 0)"
  dark-text: "oklch(1 0 0)"
  dark-text-soft: "oklch(0.74 0 0)"
  light-ground: "oklch(1 0 0)"
  light-label: "oklch(0.955 0 0)"
  light-text: "oklch(0.1 0 0)"
  light-text-soft: "oklch(0.43 0 0)"
typography:
  heading:
    fontFamily: "Sofia Sans"
    fontSize: "1.5rem"
    fontWeight: 700
    letterSpacing: "-0.01em"
  body:
    fontFamily: "Sofia Sans"
    fontSize: "0.9375rem"
    lineHeight: "1.25rem"
  size:
    fontFamily: "Sofia Sans"
    fontSize: "0.9375rem"
    fontWeight: 600
rounded:
  sm: "2.4px"
  lg: "4px"
  control: "7.2px"
components:
  label:
    backgroundColor: "{colors.dark-label}"
    textColor: "{colors.dark-text}"
    rounded: "{rounded.sm}"
    height: "56px"
  label-ticked:
    backgroundColor: "{colors.dark-text}"
    textColor: "{colors.light-text}"
    rounded: "{rounded.sm}"
    height: "56px"
---

# CleanSweep design

## Overview

Rows look like shelf labels. Everything is black, white and grey. Black with white highlights in dark mode, and the opposite in light mode. It replaced a petrol green look on 2026-12-28.

## Colors

- The values are in `app/globals.css`. Both themes have the same names, with opposite values.
- Highlighted means turned inside out. The class `inverse` gives a part of the screen the values of the other theme, so text, buttons and tick boxes in it follow by themselves. It marks ticked rows, the current drive, a picked file type, and the bar with the number of ticked programs.
- There is no red. What deletes is a solid button with a bin and a plain word, and a question comes first.
- File types on the disk map are 12 greys, `--tone-0` to `--tone-11`, biggest type first. A picked type is pure black or white, and the rest falls back to `--tone-rest`.
- Only program icons and thumbnails keep their own colours.

## Typography

- Sofia Sans for everything, numbers included. Sizes are plain text on one line ("45.2 GB"), a little bolder than what is around them.
- No second font, no big digits with small decimals, and no fixed-width digits. Big condensed sizes were tried and looked clunky.

## Layout

- Rows are separate labels with a gap of 4px, or 2px between compact rows.
- One row at the top: the heading, the buttons of that screen, and in the right corner the tabs Programs and Disk map, which never move. Screens put their part in it with `components/top-row.tsx`. Search, sorting and columns come under that.
- Folder names and sizes on the disk map only appear on blocks that are big enough for them.

## Do's and Don'ts

- Do use `inverse` for anything that is highlighted, never a new colour.
- Do keep rows memoised, and their number of elements low: it counts with 400 programs.
- Don't bring back a coloured accent, the size strip above the list, or Archivo.
