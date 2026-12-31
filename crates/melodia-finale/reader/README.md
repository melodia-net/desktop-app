# The program that reads Finale files

`melodia-finale-reader` is a small C++ program. Melodia starts it, gives it one Finale score on standard input, and gets the score back as JSON. It is separate so that a damaged file cannot take Melodia down with it.

## Build it

You need CMake 3.24 or newer and a C++20 compiler: Visual Studio 2022 or newer on Windows, GCC 13 or Clang 17 elsewhere. CMake downloads the libraries.

```sh
cmake -S crates/melodia-finale/reader -B target/finale-reader -DCMAKE_BUILD_TYPE=Release
cmake --build target/finale-reader --config Release --parallel
```

The program is then in `target/finale-reader/bin`. Melodia looks for it next to its own program. While developing, say where it is instead:

```sh
export MELODIA_FINALE_READER=$PWD/target/finale-reader/bin/melodia-finale-reader
cargo run -p melodia-cli -- inspect "My score.musx"
```

`inspect` tells what is in a Finale file and what Melodia had to leave out.

## Test it

```sh
export MELODIA_FINALE_SAMPLES=$PWD/target/finale-reader/_deps/finale_mus_reader-src/tests/evidence
cargo test -p melodia-finale
```

This reads about 1,100 sample files. Without the two variables, only the tests that need no C++ run.

## Change it

`src/score.cpp` writes the JSON, and `../src/exchange.rs` reads it. Change them together, and raise the format number in both when an existing field gets another meaning. The number of each library is pinned in `CMakeLists.txt`.

## Whose work is in it

| Library | Licence | For |
| --- | --- | --- |
| [musxdom](https://github.com/openmusx/musxdom) | MIT, © Robert G. Patterson | Finale's data and how to interpret it |
| [finale-mus-reader](https://github.com/openmusx/finale-mus-reader) | MIT, © Robert Patterson | `.mus` files |
| [smufl-mapping](https://github.com/openmusx/smufl-mapping) | MIT | The symbols of Finale's older music fonts |
| [pugixml](https://pugixml.org) | MIT, © Arseny Kapoulkine | XML |
| [zlib](https://zlib.net) and blast | zlib, © Jean-loup Gailly and Mark Adler | Compressed data in `.mus` files |

An installer that contains this program must also contain their licence texts.
