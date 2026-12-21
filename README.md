<p align="center">
  <img src="site/assets/logo.svg" width="72" height="72" alt="">
</p>

<h1 align="center">ClipCut</h1>

<p align="center">
  Type a topic. Get a fast-cut short video made from real footage.
</p>

<p align="center">
  <a href="https://github.com/adeebahmad01/clipcut/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/adeebahmad01/clipcut?color=c8ff3e&labelColor=0a0a0b"></a>
  <a href="https://github.com/adeebahmad01/clipcut/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/adeebahmad01/clipcut/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-c8ff3e?labelColor=0a0a0b"></a>
</p>

<p align="center">
  <a href="https://clipcut-sigma.vercel.app/"><b>Website</b></a> ·
  <a href="https://github.com/adeebahmad01/clipcut/releases/latest"><b>Download</b></a> ·
  <a href="docs/Installation.md"><b>Install guide</b></a> ·
  <a href="docs/Usage.md"><b>Usage</b></a> ·
  <a href="https://clipcut-sigma.vercel.app/docs"><b>Docs</b></a> ·
  <a href="ROADMAP.md"><b>Roadmap</b></a>
</p>

![ClipCut project view](site/assets/screenshot-project.png)

ClipCut writes a script about your topic, then cuts a 9:16 or 16:9 video
out of 1–3 second YouTube moments, highlighted article screenshots,
captioned memes and reaction GIFs. Stock footage is the last resort. Every
cut animates in with a sound effect. Word-by-word captions, icons and short
on-screen text sit on top, with a local AI voiceover underneath.

It runs on your own machine as one native binary with a built-in web UI.
The voice, search and downloads are free and local; the only account you
need is Claude Code, which writes the script.

```
Research → Hook → Script → Beat sheet → Visuals → Voiceover → Render
```

You can review and edit each stage before the next one runs, or turn on
**Autopilot** and get a finished `final.mp4` with a `credits.txt` listing
every source.

## Install

**Linux and macOS**, one line. It installs the binary, then offers to
install each tool ClipCut uses:

```bash
curl -fsSL https://github.com/adeebahmad01/clipcut/releases/latest/download/install.sh | sh
```

Or download an archive from the
[latest release](https://github.com/adeebahmad01/clipcut/releases/latest):

| Platform | Download |
|---|---|
| Linux x86_64 | [clipcut-x86_64-unknown-linux-gnu.tar.gz](https://github.com/adeebahmad01/clipcut/releases/latest/download/clipcut-x86_64-unknown-linux-gnu.tar.gz) |
| Linux ARM64 | [clipcut-aarch64-unknown-linux-gnu.tar.gz](https://github.com/adeebahmad01/clipcut/releases/latest/download/clipcut-aarch64-unknown-linux-gnu.tar.gz) |
| macOS Apple silicon | [clipcut-aarch64-apple-darwin.tar.gz](https://github.com/adeebahmad01/clipcut/releases/latest/download/clipcut-aarch64-apple-darwin.tar.gz) |
| Windows | Use [WSL2](https://learn.microsoft.com/windows/wsl/install) and the Linux installer |

### What it needs

| Tool | Why | Required |
|---|---|---|
| [ffmpeg](https://ffmpeg.org/download.html) | Cutting clips and encoding the video | Yes |
| [espeak-ng](https://github.com/espeak-ng/espeak-ng/releases) | Pronunciation for the Kokoro voice | Yes |
| [Claude Code](https://docs.claude.com/en/docs/claude-code/setup) | Writes the research, hooks, script and beat sheet. Run `claude` once to sign in | Yes |
| [Chromium or Chrome](https://www.google.com/chrome/) | Article screenshots and the app window | Recommended |
| [Node.js](https://nodejs.org/en/download) | Lets yt-dlp pass YouTube's player checks | Recommended |
| [Python 3](https://www.python.org/downloads/) + [unslop skill](https://github.com/theclaymethod/unslop) | Rewrites the script so it sounds less like AI | Optional |
| [Podman](https://podman.io/docs/installation) or Docker | Runs a private SearXNG search. Without it, DuckDuckGo is used | Optional |

ClipCut downloads the rest by itself on first start: the
[yt-dlp](https://github.com/yt-dlp/yt-dlp) binary, the
[Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) voice model (about
205 MB) and the SearXNG container.

Full instructions per OS are in [docs/Installation.md](docs/Installation.md).

## Run it

```bash
clipcut
```

```
  ClipCut 0.2.0 is running

  Local:   http://localhost:7878
  Network: http://192.168.1.20:7878
  Data:    ~/.local/share/clipcut

  Scan to open ClipCut on your phone:

  (a QR code of the Network URL)
```

Open either URL. The Network URL works from your phone on the same Wi-Fi:
scan the QR code printed under it with the phone's camera (`--no-qr` skips
it), or the one under **Settings → Setup**.
If Chromium is installed, an app window opens too (`--no-window` skips it).

Check that every piece is in place:

```bash
clipcut doctor
```

Or make a video without the UI:

```bash
clipcut new "Why the Moon is drifting away" --seconds 40
```

More in [docs/Usage.md](docs/Usage.md).

## Free API keys (optional)

Every key is optional and ClipCut needs none to run. Keys add more places to
find GIFs, photos, stock footage and search results. Add them in
**Settings → Keys**, or with `clipcut keys add <service>` (see
[API keys](docs/Usage.md#api-keys)). Each service takes up to five keys;
ClipCut rotates through them, rests a key that hits a rate limit, and drops
one that comes back invalid for the rest of the session.

This is the full list of services ClipCut takes a key for. Each has a free
tier you sign up for yourself; what it allows is set by the service and can
change, so check its terms before you rely on one.

| Service | ID for `clipcut keys` | Used for | Without a key | Get a key |
|---|---|---|---|---|
| GIPHY | `giphy` | Reaction GIFs | Tenor's public pages, then image search for GIFs | [developers.giphy.com](https://developers.giphy.com/) |
| Tenor | `tenor` | GIF fallback | Same as above | [Tenor API in Google Cloud](https://developers.google.com/tenor/guides/quickstart) (a Google Cloud API key) |
| Pexels | `pexels` | Photos and stock video | Wikimedia, Openverse and web images; Wikimedia Commons video | [pexels.com/api](https://www.pexels.com/api/) |
| Pixabay | `pixabay` | Stock video fallback | Wikimedia Commons video | [pixabay.com/api/docs](https://pixabay.com/api/docs/) |
| Unsplash | `unsplash` | Photos | Wikimedia, Openverse and web images | [unsplash.com/developers](https://unsplash.com/developers) (Unsplash approves each app) |
| Tavily | `tavily` | Web, news and image search fallback | SearXNG or DuckDuckGo | [tavily.com](https://www.tavily.com/) |
| Brave Search | `brave` | Web, news, image and video search fallback | SearXNG or DuckDuckGo | [brave.com/search/api](https://brave.com/search/api/) |

**When keys are used.** The free sources always go first, so a key is only
spent when they come up short:

- **Web search** tries SearXNG, then DuckDuckGo (if the fallback is on),
  then Brave, then Tavily, and stops at the first with results. Tavily is
  never asked for videos. See [search](docs/Configuration.md#search).
- **GIFs** search Tenor's public pages and image search before GIPHY and
  Tenor.
- **Photos** search web images, Wikimedia, Openverse and, for space and
  science topics, NASA's Image and Video Library before Pexels and Unsplash.
  When the search terms name a Wikipedia article, its lead photo is offered
  first if it is a freely licensed Commons file.
- **Stock video** starts with Wikimedia Commons, then NASA's library for a
  space or science topic, then Pexels and Pixabay, and keeps the keyless
  libraries ahead of the commercial services. Stock is only used
  when nothing else fits a beat.

Each service's keys are asked for together, in the order above. All the
keyless searches for a beat's queries run before any keyed one.

**Credits.** Every download is listed in the project's `credits.txt` with
the page it came from. Pexels, Pixabay and Unsplash lines include the
photographer, and Pexels and Unsplash require that credit under their
licenses, so keep the file with the video. Results from Wikimedia and
Openverse (including Wikipedia lead photos) carry their own license; ClipCut marks anything it cannot read a
permissive license for as needing review before you use it. NASA lines point
to NASA's media use guidelines instead: the library has no license field, so
ClipCut only offers a photo or clip when its record names a NASA center
and a NASA or unstated creator and never mentions another party, a license,
a logo or an insignia. Read the guidelines before publishing.

**Where keys live.** In `keys.json` in ClipCut's data directory, readable
only by your user. They are never written into a project, a video, a report
or a URL, and `clipcut keys` shows each one masked to its last four
characters.

Imgflip memes, Wikimedia, Openverse and NASA images, Iconify icons, SearXNG,
DuckDuckGo and YouTube need no keys.

## Docs

- [Installation](docs/Installation.md): every OS, every dependency, building from source
- [Usage](docs/Usage.md): the web app, the CLI, the queue, clip mode, publishing to YouTube, music and sound effects
- [Configuration](docs/Configuration.md): every `config.toml` setting
- [Troubleshooting](docs/Troubleshooting.md): fixes for common problems
- [Architecture](docs/Architecture.md): how the crates fit together
- [HTTP API](docs/API.md): the API the web UI uses

## Use footage responsibly

ClipCut pulls short clips from YouTube and other public sources and writes
every one into `credits.txt`. You are responsible for how you use what it
makes. Check the terms of the sites you take footage from and the rules of
the platform you post to. Use `youtube.channel_blocklist` to skip channels
you do not want to clip.

## Contributing

Bug reports and pull requests are welcome. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE). The bundled fonts (Anton, Archivo Black, Inter) are under the
[SIL Open Font License](assets/fonts/OFL.txt).
