# Archives: kompoz-archive

KompozR's archives, as a file manager uses them: an archive opened and listed like a folder, one file of it read,
one entry, a selection or all of it unpacked, and archives made of files and folders, with progress, cancelling and
the program's answers to errors and to names taken. Every format is KompozR's own code or a pure-Rust crate: nothing
is linked from the system, and the same API is there on every platform. The guide's "Archives" part shows it in use.
Türkçesi: [archives.md](../tr/archives.md).

## Features: each format its own

`kompoz-archive` builds only the formats a program names: an app's updater reads `tar` and `gz` on Linux and `zip`
on Windows and macOS, and builds nothing else. In the umbrella crate the library is `archive`, each format a feature
of its own:

| `kompoz` | `kompoz-archive` | What it adds | Its dependencies |
|---|---|---|---|
| `archive` | (none) | `Archive`, `create`, the `ops` types, `Format::is_available` — no format | none |
| `archive-zip` | `zip` | zip: stored and deflated entries, zip64, Unix modes, links | miniz_oxide |
| `archive-tar` | `tar` | tar: ustar, GNU long names and links, pax | none |
| `archive-gz` | `gz` | gzip (RFC 1952), `.tar.gz` with `tar` | miniz_oxide |
| `archive-xz` | `xz` | xz, `.tar.xz` with `tar` | lzma-rust2, kompoz-crypto |
| `archive-zst` | `zst` | Zstandard (RFC 8878), `.tar.zst` with `tar` | none |
| `archive-write` | `write` | the writers: `create`, each format's encoder | (lzma-rust2's encoder with `xz`) |

`Format::is_available()` says whether this build reads a format, `Format::can_create()` whether it writes it; a
format whose feature is off is refused with `Error::Unsupported`, never a missing function.

## Opening and listing

`Archive::open(path)` reads the file's first bytes and opens a zip, a tar, a tar compressed with gzip, xz or
Zstandard, or a single `.gz`, `.xz` or `.zst` file (one entry named by the file's stem). `Archive::open_with(path,
limits, observer)` takes [limits](#limits-and-safety) and an observer: a compressed tar is decoded through to list
it, its progress the archive file's bytes read, and the observer may cancel it.

- `entries()`: every entry in the archive's order, then the folders its paths imply but it doesn't list (mode
  `0o755`, time 0).
- `list(folder)`: what a folder holds, by name (`""` the archive's top); `entry(path)`: one entry, a folder's too.
- `size_of(path)`: the bytes a file or everything under a folder unpacks to (`""`: all of it).
- `read_file(path)`, `copy_file(path, out)`: one file's bytes.
- Each `Entry` has its `path` (relative, `/`-separated, checked), its `kind` (`File`, `Directory`, `Symlink(target)`,
  `HardLink(target)`, `Special` for a device or a FIFO, listed and never unpacked), its `mode` (Unix permission
  bits), its `size` and its `mtime` (seconds since 1970, UTC).
- A zip entry's `mtime` is the UTC time of its extra fields where it has one (NTFS's, Info-ZIP's extended timestamp
  `UT`, its older Unix field `UX`), else its MS-DOS time: a local time without its zone, as APPNOTE has it (Python's
  `zipfile` and most Windows zips write only that), read in this machine's local time of that date, summer time
  included (the C library's zone, `TZ` or the system's, on Linux, Android and macOS; Windows' own zone with its
  yearly rules; UTC on the web). A time the clocks showed twice (when they go back) is the earlier instant, one they
  skipped is moved later by the gap's length (03:30 in a gap from 03:00 to 04:00 is 04:30), as `java.time` resolves
  them.

A zip is read from its file (positional reads: a file of several gigabytes isn't loaded), its central directory
listed; a tar is read as a stream from its start.

## Unpacking

`archive.extract(selection, into, &options, observer)` unpacks the entries at `selection` (each with what is under
it; an empty selection: all of it) into the folder `into`, made where it isn't.

- A selected entry goes under its own name, as a file manager drags it out: `a/b/c` selected is `into/c` and what
  was under it `into/c/…`. `ExtractOptions { full_paths: true, .. }` keeps the whole path (`into/a/b/c`). An empty
  selection keeps every path as it is.
- A name taken is asked about (`Observer::conflict`): `Replace` removes what is there first, `Skip` leaves the entry
  and what is under it, `KeepBoth` puts it beside under the first free name ("report (2).pdf", "photos (2)",
  "backup (2).tar.gz"), `Merge` (folders) unpacks into the folder there, each name taken in it asked about in its
  turn. `Decision::for_all` keeps the answer for every later conflict of its kind (files, folders). A folder this
  extraction made itself is merged into without asking.
- A file is written under a hidden part name beside it (`.<name>.<part_suffix>`, `ExtractOptions::part_suffix`,
  `part` by default: Raf passes `raf-part`) and renamed to its name only when whole, its mode and time set first; a
  name taken meanwhile isn't written over (the file takes a free name). Cancelled or failed, the part file is
  removed.
- Links are made last (nothing is written through a link), folders' modes set last, the deepest first (a folder
  without write permission is filled before it loses it).
- An entry that can't be read or written is asked about (`Observer::error`): `Retry` tries it again, `Skip` leaves it
  (counted in `Report::skipped`), `Abort` stops with `Failure::Failed { path, error }`.
- `Report::placed` lists where each selected entry went (its free name where it was kept beside).

The readers' older `ZipReader::extract` and `TarReader::extract` (the updater's) unpack the whole archive into a new
or empty folder through the same engine, every check before anything is written and any problem an error.

## Making an archive

`create(sources, target, format, &options, observer)` makes `target` of `sources` (files, folders, links), each with
all it holds under its own name, a folder's entries in name order.

- zip: each file deflated (stored where it is empty), its Unix mode in the external attributes and its time in
  Info-ZIP's extended timestamp (UTC; `unzip`, bsdtar and 7-Zip restore both) and in the MS-DOS fields in this
  machine's local time (Info-ZIP's and 7-Zip's way: a reader without `UT`, Python's `zipfile` or Windows' Explorer,
  shows the files' local time), a link stored as a link, names in UTF-8,
  zip64's records where an entry or the archive passes 4 GiB or 65535 entries.
- tar: POSIX ustar headers, a pax extended header before one whose path, link, size, time or ids don't fit ustar's
  fields; the uid and gid kept (Unix), no user or group names. `.tar.gz`, `.tar.xz`, `.tar.zst`: that tar through
  the format's encoder.
- `Format::Gz`, `Format::Xz`, `Format::Zst`: a single compressed file of one file.
- A device, a FIFO or a socket among the sources is left (counted as skipped).
- The archive is written under its hidden part name and renamed when whole; where `target` was taken meanwhile, it
  takes the first free name. `Report::placed` is its path.
- `CreateOptions::level`: deflate's and gzip's 0 to 9 (6 by default), xz's preset 0 to 9 (6), Zstandard's 1 to 9
  (3).

`kompoz_archive::write` keeps the kompoz tool's reproducible package writers (`write::zip`, `write::tar`,
`write::gzip`: fixed order, one time, `SOURCE_DATE_EPOCH`). A zip of theirs keeps that time in `UT` and, in its
MS-DOS fields, as its UTC calendar time rather than the host's local time: the same bytes on every host.

## The observer

The `ops` module's types are Raf's (`raf-ops`): `Progress` (items and bytes done and in all, the entry at hand),
`Conflict`, `Answer` (`Replace`, `Skip`, `KeepBoth`, `Merge`), `Decision`, `ErrorAnswer` (`Retry`, `Skip`, `Abort`),
`Observer` (`progress`, `conflict`, `error`, `cancelled`, each with a default: no progress, keep both, abort, never
cancelled), `Failure` (`Cancelled`, `Failed`), `Report`, `free_name` and `part_name`. `Silent` is the observer of
every default. The operation calls the observer on its own thread: a program runs it on a worker thread and moves
what it is told to its UI.

## Limits and safety

- Every path is checked when the archive is opened: relative, no `..`, no root or drive, no backslash (a separator on
  Windows); `.` and empty parts are dropped. An archive with such a path isn't opened (`Error::UnsafePath`).
- A link's target must stay inside the folder it is unpacked into — checked where the link lands, so a link that
  stays inside the archive but leaves the selection's folder is refused when unpacked alone. Nothing is unpacked
  under a link or a file of the archive, nor through a link already there.
- `Limits` (default 64 GiB unpacked, a million entries, a window or dictionary of 128 MiB): an archive whose
  entries say more, a compressed tar that decodes to more, a Zstandard frame or an xz block asking for a bigger
  window is refused (`Error::TooLarge`) before the memory is taken. A zip whose entries share their data (the
  overlapping zip bomb) is refused when opened; each entry's data is held to its declared size and CRC-32.

## Zstandard: KompozR's own

The decoder reads every frame zstd writes but those made with a dictionary (refused, `Error::Unsupported`):
compressed, raw and RLE blocks, Huffman-coded literals (one or four streams, their tree's weights direct or
FSE-coded, repeated trees), FSE-coded sequences (predefined, RLE, own and repeated tables), repeat offsets, skippable
frames, the content size and XXH64 checksum checked where the frame has them. The encoder writes one frame of 128 KiB
blocks: matches found by hash chains in a window of 512 KiB (level 1) to 4 MiB (levels 6 to 9), lazily from level 3,
the repeat offsets used, literals Huffman-coded (code lengths at most 11 bits), sequences FSE-coded with the table
that costs least (predefined, one symbol or its own), a block left raw or RLE where coding doesn't pay, the checksum
always.

Its sizes beside the reference zstd 1.6.0 (bytes; release build; the test `zstd_ratios`):

| Input | Level 1 / `zstd -1` | Level 3 / `zstd -3` | Level 9 / `zstd -9` | `zstd -19` |
|---|---|---|---|---|
| words and numbers, 150 000 | 41 247 / 39 717 | 39 167 / 37 562 | 33 314 / 35 552 | 30 493 |
| text, noise and zeros, 170 000 | 44 387 / 44 071 | 42 937 / 41 986 | 38 588 / 40 526 | 35 593 |
| 1.4 MB, its first 700 KB repeated | 392 608 / 371 697 | 189 309 / 179 716 | 155 265 / 170 416 | 140 208 |
| noise, 300 000 | 300 023 / 300 019 | 300 023 / 300 019 | 300 023 / 300 019 | 300 019 |

At levels 1 and 3 it is within about 6 % of the reference; at 9 it is smaller than `zstd -9` and within about 10 % of
`zstd -19`, at about 4 MB/s (level 3: about 70 MB/s). It has no optimal parser (zstd's `btopt`/`btultra`, levels 16 and
up), no long-distance matching and no dictionaries.

## xz

The `.xz` container is KompozR's own (streams, blocks, the index and footer checked, stream padding, CRC-32, CRC-64
and SHA-256 checks — SHA-256 kompoz-crypto's); LZMA2 and the delta filter are the pure-Rust lzma-rust2
crate's, and so are the BCJ filters (x86, PowerPC, IA-64, ARM, ARM-Thumb, SPARC, ARM64, RISC-V). Its own container
keeps the dictionary limit: a block asking for more than `Limits::max_window` is refused before its dictionary is
allocated. The encoder writes one stream of one block, CRC-64.

## Tested

Against reference files the system's zstd 1.6.0 and xz 5.8.5 made (`tests/fixtures/make-compressed.py`: each level
and strategy, without a checksum, a long window, several frames and streams, a skippable frame, xz's checks, block
sizes and filters), the archives GNU tar, bsdtar, 7-Zip and Python made; what is written is read back by this crate
and by the system's `unzip`, `7z t`, GNU tar, bsdtar, `zstd -d` and `xz -d`/`xz -t` where they are installed. The
fuzz targets `zstd` and `xz` (`cargo xtask fuzz run --group archive`) decode any bytes within their limits, compare a
stream read in small pieces with the whole, and decode again what the encoder makes of what decoded.
