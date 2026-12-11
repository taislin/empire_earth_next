# empire_earth_next

*Empire Earth: The Art of Conquest* (Stainless Steel Studios / Sierra, 2002), rebuilt from source for today's
machines. It is still the same classic game, and we keep improving it.

The project began from the community's source reconstruction of the game. Since then it has been rebuilt with a
modern toolchain and is being ported to Rust one piece at a time. It runs on Windows, macOS and Linux from a single
codebase.

This repository contains no game data from the original release. You need a legal copy of the game to play.

## Goals

- **The same classic game, made better.** The epochs, the units, the civilization builder, the scenarios and the
  feel of a 2002 RTS all stay. Within that, we fix what was broken, smooth what was awkward and improve what was
  weak, such as the computer players. Changes come in small steps, so the game stays playable the whole way.
- **Clean code.** The game is moving from its original C++ to Rust, one whole class at a time, with no throwaway
  layers left behind. The aim is a codebase people can read and change with confidence. At the start there were
  about 584,000 lines of C++ in 1,487 files; now there are about 56,000 lines in 43 files, and the goal is zero.
- **Tested.** Every change runs through automated checks before it reaches `main`:
  - seeded games that must play out exactly as before;
  - recorded game states that must still match;
  - saved games that load back identically;
  - live tours of the menus, the editor and a match;
  - a full game between two computer players;
  - a LAN game through the lobby.

  The game is deterministic, so any change in behaviour shows up and has to be explained.
- **Moddable.** The game's rules are data. The unit and tech tables, combat, the epochs, the civilization powers
  and the computer players' personalities are plain text files (CSV and YAML) that you can edit. The computer
  players are Lua scripts. Several of the original's fixed limits are lifted, and more are planned
  (`docs/MODDING_PLAN.md`).
- **Portable and open formats.** One program per platform, with no registry, no installer and no old DLLs. Models
  are glTF, textures are PNG, and settings live in one `config.yaml`.

There is no aim to stay compatible with the original's data files, saved games or online play.

## Where it stands (December 2026)

| Platform | State |
|---|---|
| Windows x86_64 | Plays: the menus, random maps, games against computer players, LAN games through the lobby, the scenario and campaign editors, the civilization builder. |
| macOS (Apple Silicon) | Plays: the menus, the lobby, games against computer players. |
| Linux x86_64 | Builds and runs; it runs the headless test games. Play with the real data is less tried. |

- **Data:** `data/db` (the tables and rules) and `data/ai` (the computer players) are in this repository. The
  models, textures, sounds, music and fonts come from the media release
  [open-media-38dc66f1e](https://github.com/Protryon/empire_earth_next/releases/tag/open-media-38dc66f1e)
  (`ee_open_media-38dc66f1e.zip`); the optional 4x textures (1.3 GB) from
  [open-textures-4x-cb74e27](https://github.com/Protryon/empire_earth_next/releases/tag/open-textures-4x-cb74e27)
  (`ee_textures_4x-cb74e27.zip`).
- **Computer players:** three, all in Lua (`data/ai`). They are "Classic", a port of the original game's computer
  player; "Boom", an economic opener; and "Age of AI", a port of Grille's
  [Empire Earth: Age of AI](https://github.com/Grille/Empire-Earth-Age-of-AI).
- **Movies:** none. The game skips them, as the original did when a movie file was missing.
- **Online:** the original online services are long gone. The lobby works for LAN games.
- **UI (`iced` migration):** all 29 screens are drawn by `iced`. Their per-screen `ui_iced.*` switches in
  `config.yaml` are all on by default; `false` brings back the original toolkit's screen, kept only so
  `tools/iced_compare.py` can gate visual parity against it at `1024×768` until Phase 3 deletes the toolkit
  ([docs/progress/iced-phase3-plan.md](docs/progress/iced-phase3-plan.md)). A `config.yaml` written by an older
  build keeps the `false` it saved: delete its `ui_iced` block. See [docs/progress/iced-migration-plan.md](docs/progress/iced-migration-plan.md) and
  [docs/progress/iced-followup.md](docs/progress/iced-followup.md) for current parity gate reports.
- **Bugs:** known ones are tracked in the [issues](https://github.com/Protryon/empire_earth_next/issues). Wide
  screens, for example, still show parts of the old 4:3 layout in places.

## Playing it

The game is one program plus one `Data` folder. Part of `Data` comes from this repository: `data/db` holds the
tables and rules, and `data/ai` the computer players. The rest (the models, textures, sounds, music and fonts)
comes from this repository's [releases](https://github.com/Protryon/empire_earth_next/releases), and
`tools/fetch_data.py` downloads it for you. The optional 4x textures add 1.3 GB.

For now you build the game yourself. It takes a few minutes.

**Windows.** From a fresh clone, one command checks the requirements under [Building](#building) (and installs
what is missing with winget), fetches the pinned SDL3 sources and fonts, builds the game, and pulls the media
releases:

```
git clone https://github.com/Protryon/empire_earth_next && cd empire_earth_next
python -I setup.py                          # add --check to only report what is missing, --no-install to not install
set EE_DATA_ROOT=%CD%\build\data-root       # cmd; PowerShell: $env:EE_DATA_ROOT = "$PWD\build\data-root"
build\game\EE-AOC.exe
```

`setup.py` also takes `--no-data` (do not download the media), `--4x` (also the optional 1.3 GB textures),
`-j N`, and `--play-dir DIR` (a stand-alone play folder). The manual steps:

1. Install the requirements in [docs/DEVELOPING.md](docs/DEVELOPING.md#building): LLVM, the Visual Studio 2022
   Build Tools, Rust, Python 3.12, CMake, Ninja and 7-Zip.
2. Install the GitHub CLI (`winget install GitHub.cli`, then `gh auth login`); `fetch_data.py` uses it.
3. Then run:

```
git clone https://github.com/Protryon/empire_earth_next && cd empire_earth_next
python -I tools/fetch_posix.py sdl3 fonts   # the window library's sources and the built-in fonts
python -I tools/build_game.py -j 10         # -> build\game\EE-AOC.exe, EE-SIM.exe
python -I tools/fetch_data.py               # the media (add --without textures-4x to skip the 1.3 GB)
set EE_DATA_ROOT=%CD%\build\data-root       # PowerShell: $env:EE_DATA_ROOT = "$PWD\build\data-root"
build\game\EE-AOC.exe
```

`fetch_data.py` also makes `build/data-root`: its `Data` is a link to `data/` (the repository's db and ai plus the
media), beside the `Users` folder and the `.cfg` files. The game's settings (`config.yaml`) and logs land there.

**macOS (Apple Silicon) and Linux.**
1. Install the requirements in [docs/DEVELOPING.md](docs/DEVELOPING.md#linux-and-macos). On a Mac: `brew install
   cmake ninja python@3.12 rustup`, then `rustup-init -y`.
2. Then run:

```
python3.12 -I setup.py                       # checks/installs the tools, fetches data, builds the game
```

or the manual steps:

```
python3.12 -I tools/fetch_posix.py sdl3 fonts
python3.12 -I tools/xbuild.py game -j 8      # -> build/xbuild/<target>/game/ee-aoc (macOS: also Empire Earth AoC.app)
python3.12 -I tools/fetch_data.py
EE_DATA_ROOT=$PWD/build/data-root build/xbuild/<target>/game/ee-aoc
```

`<target>` is `macos-arm64` or `linux-x86_64`.

`setup.py` uses Homebrew on macOS and apt on Debian/Ubuntu; `--no-install` only reports missing packages.

**Staying up to date:** `git pull`, build again, and run `tools/fetch_data.py` again. It downloads only the media
parts that have a newer release. The tables, rules and computer players come with `git pull`.

Or one command:

```
python -I update.py                         # git pull, refresh the pinned toolchain, rebuild, fetch changed media
```

`update.py` pulls the current branch from its upstream (merge, never rebase), fetches the pinned SDL3 sources and
fonts, refreshes `build/open_data/tree` when it exists, rebuilds, and downloads only the media release parts that
are newer than the ones already in `data/`. Use `--no-pull`, `--no-build`, `--no-data`, `--4x`, `--remote NAME`
and `--branch NAME` to narrow it.

The game's settings (`config.yaml`) and its logs are written to `build/data-root`.
`python -I tools/make_play_dir.py C:\EE-play --data build/data-root` makes a stand-alone folder to play from.

`python -I tools/update_play_dir.py C:\EE-play` refreshes an existing play folder with the current build (exe, pdb,
`Data/db` and `Data/ai`) while preserving its `config.yaml` and `Data/ai/ageofai/settings.lua` (the LLM key). Use
`--data` to refresh the media too.

## Modding

Edit the files under `data/db` and `data/ai`; the game reads them directly the next time it starts.
- **Rules documents:** `combat.yaml`, `gameoptions.yaml`, `civbuilder.yaml`, `civpowers.yaml`,
  `aipersonalities.yaml` and `epochs.yaml`.
- **Game tables:** units, techs, effects and the rest, in CSV and YAML.
- **Computer players:** each one's Lua script, plus `ais.json`, the manifest the lobby's choices come from.

The formats are described in `docs/DATA_FORMATS.md`, `docs/MODEL_FORMATS.md` and `docs/MODDING_PLAN.md`; the Lua
interface is in `docs/AI_LUA_PLAN.md`.

### LLM (Age of AI)

The "Age of AI" computer player can speak with an LLM. Its transport and persona are configured in
`data/ai/ageofai/settings.lua` (the `[llm]` block); the per-player persona is dealt in `data/ai/ageofai/personas.lua`.
To run a local LLM server for it (or point it at a hosted one), use the helpers in `tools/llm/`:

```
python -I tools/llm/setup_llm.py             # download/configure a local model (see the script's -h)
python -I tools/llm/run_llm.py              # run the local server the game talks to
```

`tools/llm/setup_llm.bat` / `setup_llm.ps1` and `run_llm.bat` / `run_llm.ps1` are the Windows wrappers. The game
itself needs no extra flags; with `ai.scenario_engine: "ageofai"` (or `EE_AI_ENGINE=ageofai` for testing) the
computer players use it.

## Reporting bugs and contributing

Bug reports are very welcome: open an [issue](https://github.com/Protryon/empire_earth_next/issues). Include:
- what you did and what you saw (a screenshot helps a lot);
- your platform and screen size;
- the game's log from that session.

Each game writes a log, `Logs/game-<date>-<time>.log`, in the data root (`build/data-root` if you followed the steps
above). It records every player's state through the game, and anything you type in the chat. `python -I
tools/game_log.py` summarises the newest one.

To work on the code, start with [docs/DEVELOPING.md](docs/DEVELOPING.md): the build, the data pipeline, the
headless simulation and the test tools. Changes are merged only after the checks above pass; `CLAUDE.md` lists
them. Keep one concern per change. History is merged, never rebased.

## Documentation

| Document | What it covers |
|---|---|
| [docs/DEVELOPING.md](docs/DEVELOPING.md) | building, data, Linux and macOS, testing and benches |
| [PORT.md](PORT.md) | how the port is done and where it stands |
| [PORT_LEARNINGS.md](PORT_LEARNINGS.md) | every problem met so far and its fix |
| [docs/RUST_PLAN.md](docs/RUST_PLAN.md), [docs/progress/](docs/progress/) | the move to Rust, area by area |
| [docs/MODDING_PLAN.md](docs/MODDING_PLAN.md), [docs/DATA_FORMATS.md](docs/DATA_FORMATS.md), [docs/MODEL_FORMATS.md](docs/MODEL_FORMATS.md) | rules as data, the file formats |
| [docs/AI_RESEARCH.md](docs/AI_RESEARCH.md), [docs/AI_LUA_PLAN.md](docs/AI_LUA_PLAN.md) | the computer players |
| [tools/harness/README.md](tools/harness/README.md) | the live-game test harness |

## License

No license is granted. Empire Earth is the property of its rights holders. The third-party libraries under
`src/ThirdParty/` keep their own licenses, as do the Rust crates the build fetches. Among them is Lua 5.5 (MIT;
Lua.org, PUC-Rio), the computer players' script language, compiled from the `lua-src` crate's sources.

The "Age of AI" computer player (`data/ai/ageofai/`) is a Lua port of Grille's
[Empire Earth: Age of AI](https://github.com/Grille/Empire-Earth-Age-of-AI) (GPL-3.0, Copyright Grille and the Age
of AI contributors), ported with the author's permission. Those files are GPL-3.0 (`data/ai/ageofai/LICENSE`), and
`data/ai/ageofai/UPSTREAM` names the upstream commit they follow.
