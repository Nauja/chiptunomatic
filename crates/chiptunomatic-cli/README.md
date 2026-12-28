# chiptunomatic-cli

Turn any file into a chiptune from the terminal. The same file always produces the same tune, in one of nine modes: chiptune, lofi, rock, metal, rap, trap, toy, samba and koto.

## Install

```sh
cargo install chiptunomatic-cli
```

On Linux, install the ALSA headers first, for example with `sudo apt-get install libasound2-dev pkg-config`. Pre-built binaries are attached to every [GitHub release](https://github.com/Nauja/chiptunomatic/releases/latest).

## Use

The command is named `chiptunomatic`:

| Command | Action |
|---|---|
| `chiptunomatic` | Browse the files and play them |
| `chiptunomatic song.bin` | Play a file |
| `chiptunomatic song.bin -m lofi` | Play it in another mode |
| `chiptunomatic song.bin -o song.wav` | Write a WAV file and exit |
| `chiptunomatic song.bin --info` | Print the key, tempo, chords and duration |

Press `?` in the player to see the keys. The options, the keys and the config file are described in the [documentation](https://github.com/Nauja/chiptunomatic#usage).

To generate songs from Rust, use the [`chiptunomatic`](https://crates.io/crates/chiptunomatic) library. There is also a [web version](https://nauja.github.io/chiptunomatic).
