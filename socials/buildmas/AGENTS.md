# Buildmas walkthrough

Buildmas is a daily series of launches on X until Christmas, one a day, posted
as one thread on @runstruo: each day's post is titled `buildmas day N/12 🎄`
and quote-posts the day before. This template is the video for a day that
launches an API: the code types itself out one step at a time in the docs
code window, each step is named and explained beside it, and a terminal shows
the result. Rendering, design and approval rules are in
[`../AGENTS.md`](../AGENTS.md).

## Fill in the card

Copy `day-01.json` to `day-<NN>.json`:

| Field | Value |
| --- | --- |
| `day` | `<b>buildmas</b> · day N/12 🎄` |
| `title`, `subtitle` | what launched, in at most two short lines |
| `language`, `keywords` | the code window's label and the words highlighted as keywords |
| `preamble` | code shown from the start, such as imports |
| `steps` | three to five `{ label, caption, code }`; `code` is appended as typed, so start it with `\n` for a blank line |
| `run` | terminal lines, each shown `after` seconds following the previous one |
| `video` | `fps`, typing speed in `chars_per_second`, `hold` after each step, `end_hold` at the end |

Keep the code to about 14 lines and the terminal to four, or they clip. Then
run `socials/render.sh socials/buildmas/day-<NN>.json`, which writes an MP4
and its last frame as a PNG. Watch the video before posting it: the code must
be real API calls from the docs.
