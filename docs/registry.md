# The local package registry (first slice, 9.721)

A registry is a directory. This is the format and the rules of the tools that read and write it (`siq pkg`, `siq add`); the short sheet for models is `siq topic registry`. Written to be read without the compiler: a reader can be built from this text alone.

## Layout

```
registry.toml                      format = 1 / kind = "directory"
index/<first two letters>/<name>   one file per package, append only
blobs/<HASH>.siqpkg                one archive per release, written once
sbom/<name>/<version>.json         the release's bill of materials
```

`HASH` is 64 lower-case hexadecimal digits. A name is `[a-z][a-z0-9_]*`, at most 64 bytes (a one-letter name is its own directory). Nothing else is ever written: no names or addresses of people or machines, no times.

## Index file

Text, `\n` line ends, UTF-8. The first line is `format 1`; a format that is not 1 is refused. Then `package NAME` (it must be the file's name), then one line per release in the order they were published:

```
release VERSION HASH size=N edition=E caps=a,b uses=x,y deps=name@req,name@req
```

`VERSION` is `MAJOR.MINOR.PATCH`; `size` is the length of the canonical stream in bytes; `caps` is the package's `[caps] allow`; `uses` the effects its code declares (the `uses` record of `siq.lock`); `deps` its dependencies as `name@requirement`. `-` is an empty list. Fields that are not known are ignored and so are lines of another kind (a later format adds fields, never changes these); a version listed twice, a line that is not `release` with a valid version and hash after the header, and a package line of another name are errors. A release line of one dependency-free package is about 130 bytes, so an index of 1,000 releases is about 130 KB; the whole file is read to answer one question, which is fine at this size and is what a later HTTP form would cache short.

Publishing appends one line (the file is rewritten whole through a temporary file and a rename, so a reader sees the old or the new file). A version that is there with another hash is refused: a version is never reused.

## Archive

```
bytes 0-5   SIQPKG
byte 6      format, 1
byte 7      method: 0 stored; 1 is reserved (raw DEFLATE) and refused by this reader
then        the stream
```

The stream is a list of records `PATH NUL LENGTH NUL BODY` (NUL is a zero byte, LENGTH is decimal digits with no sign and no leading zero, at most nine). The first is `siq.toml`, then the `.sq` files under `src/` sorted by name; a file that a source embeds (`comptime embed`) follows its source as `embed PATH`. Names are relative to the package with `/`; the text of `.sq` files and the manifest has LF line ends whatever the system. The SHA-256 of the stream is the identity of the package (`lockfile.package_hash`, the `dep` hash of `siq.lock`, the blob name): there is one definition, and it equals what the lock has always recorded for a `path` dependency.

Limits (all checked before the bytes they limit are read): 2,000 files, 4,194,304 bytes a file, 16,777,216 bytes of stream, 200 bytes and 12 segments a name. A name is refused when it is empty, absolute, has `..`, `.`, an empty segment, a `:`, a `\`, a NUL or control byte, a Windows device name or a segment of only dots and spaces, or differs from another only by case; the first file must be `siq.toml`; a length that is past the end of the stream is a cut or a lie. A compressed archive is refused: expanding it needs a bounded inflater (`compress.inflate_max`, 9.293), which the pinned seed's library does not have; the method byte is reserved so that nothing else changes when it does.

Pack reads the package as `lockfile.canonical_stream` does and, before it writes, reads its own result back through the same reader, so the archive that pack makes is one that every reader accepts. It refuses a secret-looking name anywhere in the package directory (`target`, `.git` and `.siq` are skipped), a source that is not UTF-8 and a path dependency at publish time. Packing twice gives the same bytes (publish checks it). Links are refused when the library has `fs.is_link` (7.3b); until then pack follows one, and the test for the refusal is written and ignored.

## Selection

A requirement `R` of a name means: a release of the breaking line of `R` (its major, or `0.minor` while the major is 0, `0.0.patch` while both are 0) that is at least `R` padded with zeros. A build holds, for each name and line, the smallest release that meets the largest requirement of that line (a requirement is the minimum written in a manifest or an index line). A newer release never enters by itself. Requirements are followed from the root's registry dependencies breadth first with names and requirements sorted, so the result does not depend on any order. Failures: two lines of one name (the message gives both paths from the root), a requirement above the newest release of its line, a name the registry does not hold (with the nearest names).

## Where things are written

`siq add` writes the dependency in the manifest, `registry` being the directory as the user gave it with `/` for `\`; unpacks every selected release into `.siq/pkg/NAME` after judging the archive; copies the archive into `.siq/cache/HASH.siqpkg`; and writes the lock with the hash of each unpacked tree. It asks nothing of the network and changes nothing if any step before the manifest fails; if the dependencies of the new manifest cannot be resolved the manifest is put back. `.siq/` is a cache: `siq pkg fetch` makes it again from the lock, the cache and the registry, and `siq pkg verify` compares it with all three.

## Decisions

See `docs/design.md` section 8 (the local registry). Open: the signed checksum log (9.131), release statuses (9.133), scopes and the `use` spelling (9.172), `siq update` (9.173, 9.135), the CycloneDX document of `siq sbom` with licences (9.116), HTTP serving (9.175), the bounded compressed method, the link check at pack time.
