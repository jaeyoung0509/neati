# README media

`neati-intro.webp` is the crew tidying a room until the word neati remains. It is
rendered from `design/crew/film.html` and `design/crew/room.js` with the same
characters the app uses:

```bash
node design/crew/bake.mjs film
```

The bake needs Google Chrome and `ffmpeg`. Every frame is a function of time, so
the same source gives the same film. Bake it again when a character changes.

`home.png`, `clean.png` and `ai.png` are captured at 1180×760 (2x) from the
browser preview (`just dev-web`), so the numbers are the preview's sample data,
not a real machine. Capture them again when the interface changes.
