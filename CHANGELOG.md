# Changelog

All notable changes to ClipCut are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Images from NASA's Image and Video Library for space, science and aviation
  beats, no key needed. The library has no license field, so a photo is only
  offered when its record names a NASA center and a NASA or unstated creator
  and mentions no third party, license, logo or insignia; it is credited to
  NASA's media use guidelines rather than marked public domain. (CC-061,
  images)

- Footage from the same NASA library for space, science and aviation beats
  that call for stock video, no key needed, after Wikimedia Commons and
  before Pexels and Pixabay. A video passes the same check as a photo, the
  smallest MP4 NASA serves is downloaded, and a clip longer than stock
  allows is dropped like any other stock video. (CC-061, footage)

- A pronunciation dictionary: Settings → Pronunciations (or the new
  `pronunciations.toml` in the data folder) tells the voice how to say a
  word or phrase in every project, and selecting a word in a project's
  script offers "Fix pronunciation" for that project only. The voice reads
  a respelling or Kokoro phonemes while the captions keep the real
  spelling. (CC-056)

- The mock server (`tools/mock-server.mjs`) now fakes the Queue page, clip
  mode, topic ideas and YouTube publishing, plus square renders and
  `extra_formats`, so every page can be worked on without the backend. A
  smoke test (`tools/mock-smoke.mjs`) checks the routes in CI, and
  [CONTRIBUTING.md](CONTRIBUTING.md#working-on-the-ui) lists the `MOCK_*`
  flags.

- Keyboard shortcuts: `?` lists the keys, `g h` / `g q` / `g s` jump to
  Projects, the Queue and Settings, `j` / `k` step through the beat sheet,
  `Enter` opens the selected beat, `r` re-runs a stage, `c` continues the
  pipeline, `Ctrl+Enter` submits the project form and `Space` plays the
  voiceover. Switch them off under Settings → Preferences → Interface.
  (CC-022)

- The mock server has a NASA footage record (`mars mock-video`) and its
  files, so the stock path can be run offline.

- The mock server's `POST /projects` no longer crashes on a mistyped map
  key.

### Changed

- CI now fails on unformatted code or any Clippy warning. The workspace is
  formatted once and every existing warning is fixed, with no behavior
  changes; [CONTRIBUTING.md](CONTRIBUTING.md#checks) lists the commands
  to run before pushing. (CC-012)

- The README's "Free API keys" table now lists all seven services ClipCut
  takes a key for, including Unsplash, Tavily and Brave Search, with where
  to get each, what is used without it, when keys are asked for and how
  each source is credited. A test keeps the table in step with the code.
- A beat whose download times out, drops its connection or gets HTTP 429
  or a 5xx error now fetches the same visual again, after about 1 second
  and then 3, before ClipCut tries another result or kind of visual. The
  beat shows "Retrying (2/3)", a beat spends at most 20 seconds on retries,
  and final errors such as a 404 still move on at once. Choosing a search
  result for a beat retries the same way.

### Added
- Beat timeline (CC-016): under the project's preview, every beat is a block
  as wide as its share of the voiceover, colored by its kind of visual. Play
  moves a playhead along it and highlights the beat being spoken, here and in
  the Visuals list; clicking a block jumps to that beat and shows its frame.
  Before the voiceover, blocks are sized by word count.
- ClipCut can be added to a phone's home screen (CC-026): the app serves an
  installable web app manifest and icons, and opens in its own window clear
  of the status bar. **Settings → Setup → Keep ClipCut on this phone** shows
  what the current browser can do, with an **Install ClipCut** button when
  the browser offers one. Over the default plain-HTTP Network URL it says
  honestly that you get a shortcut (its own window on an iPhone, a browser
  tab on Android) and how to get a full install with an HTTPS address. A
  notice appears when the phone is offline or can't reach the computer.
- Wait out Claude usage limits in the batch queue (CC-003): when Claude
  Code reports a usage or rate limit, the queue pauses automatically until
  the reset time parsed from the CLI's message (or backs off from 15 minutes,
  doubling up to 2 hours) and carries on with the remaining items without
  failing them. The Queue page and `clipcut queue` show
  "Paused until HH:MM: Claude usage limit". Single project runs show
  "Claude usage limit: try again at HH:MM" without retrying automatically.

- Shared asset cache for downloaded visuals: visual assets (YouTube cuts, GIFs,
  stock clips and images) are cached in `<home>/cache/assets/` keyed by provider
  and source URL (and segment timestamps for YouTube). When beats are re-run,
  projects are duplicated, or the same media is used again, ClipCut links from
  the cache instead of downloading again. The cache respects `cache.max_gb`
  (default 5 GB) in `config.toml` and evicts least recently used items after
  each Visuals stage.
- `clipcut doctor --report` and Settings → Setup write a bug report file
  (`clipcut-report-<date>.txt`) containing system info, doctor checks, tool
  versions, masked configuration, key states without key text, the last
  500 log lines, and the project list without topics or scripts. Private
  keys, OAuth secrets, tokens, cookies and email addresses are automatically
  redacted.
- Rotating log files in `<home>/logs/clipcut.log` at info level (or
  `RUST_LOG`), rotating at 5 MB and keeping up to three old files.
- `GET /api/report` and a "Save bug report" button in Settings → Setup to
  download the report file directly from the web app.

- `clipcut clean` and Settings → Storage show how much space the download
  cache, old renders, leftover temporary files and the app window's
  browser profile take, and remove the ones you pick (`--cache`,
  `--renders --older-than 30d`, `--temp`, `--browser`, `--all`). It asks
  first unless you pass `--yes`, and `--dry-run` lists every file it would
  remove. A cleaned project keeps its beats and voiceover, so
  `clipcut render` makes the video again. Running projects are skipped, and
  keys, settings, the queue, voice models and music are never touched.
- Wikipedia lead photos: when an image beat's search terms name a person,
  place or thing with a Wikipedia article, its lead photo is offered first
  as "… (Wikipedia lead image)", but only when the file is on Wikimedia
  Commons with a free license. Research also gets the article's lead
  section as one labeled source for Claude to weigh.
- Search and filter projects on the home page: a search box matches topics
  and titles as you type (ignoring case and accents), chips filter by
  status, format and kind, and a menu sorts by newest, oldest, recently
  updated or longest. The page shows "3 of 48 projects" with a Clear
  button, and the search and filters live in the URL, so a reload or a
  bookmark keeps them.
- `clipcut list --status`, `--format`, `--kind` and `--search` (`-s`)
  filter the list the same way, using the words from the STATUS column.
- `clipcut list --sort newest|oldest|updated|longest` orders projects as
  the app's Sort menu does, and `clipcut list --json` prints the filtered,
  sorted list as JSON for scripts.

## [0.2.0] - 2026-11-03

### Added

- Publish to YouTube from the app or `clipcut publish`, with privacy and
  scheduled release times, using your own free Google Cloud OAuth client.
- Batch queue: a Queue page and `clipcut batch topics.txt` make videos one
  after another, and can publish each one as it renders.
- Topic ideas from Google Trends or the news, in the app and with
  `clipcut ideas`.
- Clip mode: cut the best moments of a long YouTube video into captioned
  shorts (`clipcut clip <url>`).
- Caption styles: Pop, Hormozi, MrBeast, Minimal and Karaoke.
- 1:1 square format, and exporting the other formats from the same edit.
- YouTube upload defaults under Settings → Preferences (`[publish]` in
  `config.toml`): the default privacy, the category and "made for kids".
  Uploads now use them; publishing without a privacy is private unless you
  change the default.
- `clipcut list` prints every project's ID, status (running, failed,
  stopped before a stage, rendered or published), length and topic, newest
  first, so you can find the ID for `run`, `render` and `publish`.
- `run`, `render` and `publish` accept the last few characters of a
  project ID (`clipcut render 3fa9c1`), its start, or `latest` for the
  newest project. An ambiguous ID lists the projects it matches.
- `clipcut show <id>` prints one project: its topic, title and video
  settings, how long each stage took or why it failed, the path of every
  file it made (flagging missing ones) and its YouTube links. `--path`
  prints only the video's path and `--json` the whole project, for scripts.
- `clipcut delete <id>...` removes projects and their files. It lists
  what it matched with the space it frees and asks first (`--yes` skips
  that), skips running projects unless you pass `--force`, and goes
  through the app when it is running.
- `clipcut queue` shows the batch queue (each item's status, project,
  publish plan and topic, with its video link or error) and can pause,
  resume, retry, remove and clear items, through the running app or in
  `queue.json` when it isn't running. `--json` prints the whole queue.
- `clipcut completions <shell>` prints a tab-completion script for bash,
  zsh, fish, elvish or PowerShell. It completes commands, options, and the
  accepted values of `--from`, `--format`, `--captions`, `--privacy`,
  `--publish` and `setup`, which `--help` now lists too.
- `clipcut config` prints the settings and gets, sets and unsets single
  ones (`clipcut config set video.format horizontal`), checking each value
  like the app does. Changes go through the running app, which uses them
  at once, and it can fix a config.toml that ClipCut won't start with
  (which the error now points to). `--path` prints where the file is and
  `--json` prints every setting.
- `clipcut render <id>` takes `--format`, `--horizontal`, `--captions`
  and `--also`, so a finished project can be rendered again in another
  format or caption style, or with other extra formats (`--no-also` drops
  them), without redoing the visuals or voiceover. With the app running
  the change goes through it.
- `clipcut duplicate <id>` copies a project to try another take, as the
  app's Duplicate button does: the research, hook and script are kept and
  the later stages are made again by `clipcut run`. With the app running
  the copy goes through it.
- `clipcut stop <id>...` stops projects the app is making, as the
  project page's Cancel button does, and says how to carry on with
  `clipcut run`. `--force` marks a project stopped when ClipCut quit while
  it ran. Ctrl-C in `clipcut new`, `run` and `render` now stops the
  project too, rather than leaving it marked as running.
- `clipcut edit <id>` changes a project's topic, notes, length, voice,
  script (`--script file.txt`, or `-` for stdin) and YouTube title,
  description and hashtags, as the project page does, and says what to run
  to make the video again. With the app running the change goes through
  it.
- `clipcut keys` lists the free API keys, masked, and adds, removes and
  clears them as Settings → Keys does. A key can be pasted at a prompt or
  piped in so it stays out of shell history. With the app running the
  change goes through it, and the list shows which keys are resting after
  a rate limit or were rejected.
- `clipcut voices` lists the narration voices that `--voice` and
  `tts.voice` take, with the default marked, and `clipcut voices say
  <voice>` writes a short WAV sample of one (or of a blend such as
  `af_heart:0.6+am_michael:0.4`), saying which voice spoke if that one
  isn't available. `--voice` now tab-completes the voice IDs.
- `clipcut` prints a QR code of the Network URL under it, so a phone's
  camera opens the app without typing the address, and Settings → Setup
  shows the same code on a computer (`GET /api/status/qr.svg`). `--no-qr`
  leaves it out, as does output that isn't a terminal. When the app only
  listens on `::1` or another loopback address, the Network line now says
  "not exposed" and `/api/status` returns no `network_url`, and a specific
  `--host` address is shown as it is instead of the guessed LAN address.
- `clipcut beats <id>` lists a project's beat sheet: each beat's time,
  visual kind, status, source and narration, with any errors (`--json` for
  scripts). `lock` and `unlock` choose which visuals `clipcut run --from
  assets` keeps, and `redo` finds a new visual for single beats now,
  optionally with another `--kind` or `--query`. With the app running the
  changes go through it. Locking or unlocking a beat in the app no longer
  clears the rendered video.
- `clipcut beats <id> use <beat> <file>` shows your own video, GIF or
  image on a beat and locks it, as the upload button on a beat in the app
  does. The file is checked and copied into the project, and with the app
  running it goes through the app's upload.
- `clipcut beats <id> search <beat>` lists up to 12 visuals a beat could
  show, with their source, length and a link, without downloading any
  (`--kind` and `--query` look for something else), and `choose <beat>
  <n>` downloads one onto the beat and locks it, as searching and picking
  on a beat in the app does. `choose <beat>` lists the results again. With
  the app running both go through it.
- `clipcut export <id> [folder]` copies a rendered project's video, extra
  formats, captions, thumbnail and credits into a folder (made if needed),
  named after the title as the app's download buttons name them. `--only
  main,srt` picks some, and nothing is replaced without `--force`.
- `.srt` and `.vtt` caption files and a 1280×720 thumbnail with every
  render.
- Docs for all of the above in Usage, Configuration, API, Architecture and
  Troubleshooting, including the Troubleshooting → Publishing section the
  app links to.

## [0.1.0] - 2026-10-09

First public release.

- Web app and CLI that turn a topic into a 9:16 or 16:9 short video.
- Stages: research, hook, script, beat sheet, visuals, voiceover and
  render, each with review and re-run, plus an Autopilot mode.
- Visuals from YouTube moments (cut to 1–3 seconds), highlighted article
  screenshots, captioned Imgflip memes, GIPHY and Tenor GIFs, Wikimedia and
  Openverse images, Iconify icons, and Pexels and Pixabay stock footage.
- Local Kokoro-82M voiceover with word-timed captions; eSpeak and custom
  command fallbacks.
- Synthesized sound effects on every cut, optional music beds with ducking.
- `credits.txt` listing every source in each video.
- Automatic setup of yt-dlp, the Kokoro model and a SearXNG container.
- `clipcut doctor` checks every dependency and suggests the fix.
- Rotation of up to five API keys per service, with rate-limit rests.
- Release binaries for Linux (x86_64, ARM64) and macOS (Apple silicon),
  and a one-line installer.

[Unreleased]: https://github.com/adeebahmad01/clipcut/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/adeebahmad01/clipcut/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/adeebahmad01/clipcut/releases/tag/v0.1.0
