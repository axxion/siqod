# The local package registry (first slice, 9.721)

A registry is a directory. This is the format and the rules of the tools that read and write it (`siq pkg`, `siq add`); the short sheet for models is `siq topic registry`. Written to be read without the compiler: a reader can be built from this text alone.

## Layout

```
registry.toml                      format = 1 / kind = "directory"
index/<first two letters>/<name>   one file per package, append only
blobs/<HASH>.siqpkg                one archive per release, written once
sbom/<name>/<version>.json         the release's bill of materials
```

`registry.toml` is read as the TOML it is: `format` must be the number 1 and `kind`, when it is there, `"directory"`; a directory with files and no such `registry.toml` is not a registry and nothing is written into it.

`HASH` is 64 lower-case hexadecimal digits. A name is `[a-z][a-z0-9_]*`, at most 64 bytes (a one-letter name is its own directory). Nothing else is ever written: no names or addresses of people or machines, no times.

## Index file

Text, `\n` line ends, UTF-8. The first line is `format 1`; a format that is not 1 is refused. Then `package NAME` (it must be the file's name), then one line per release in the order they were published:

```
release VERSION HASH size=N edition=E caps=a,b uses=x,y deps=name@req,name@req
```

`VERSION` is `MAJOR.MINOR.PATCH`, each part at most 18 digits; `size` is the length of the canonical stream in bytes; `caps` is the package's `[caps] allow`; `uses` the effects its code declares (the `uses` record of `siq.lock`); `deps` its dependencies as `name@requirement`. `-` is an empty list. Fields that are not known are ignored and so are lines of another kind (a later format adds fields, never changes these); a version listed twice, a line that is not `release` with a valid version and hash after the header, a package line of another name and one that is missing or comes after a release are errors. A release line of one dependency-free package is about 130 bytes, so an index of 1,000 releases is about 130 KB; the whole file is read to answer one question, which is fine at this size and is what a later HTTP form would cache short.

The line repeats what the archive says, so that a selection needs only the index; the archive is what counts. A reader that takes a release reads its manifest and sources and compares: another name, version, size, edition, `caps` or `deps` than the line has is an error (the registry is damaged or was changed). `uses` is worked out from the sources again, and it is that list, not the line's, that a gain is judged by; `siq pkg verify` and `siq pkg audit` report a line whose `uses` leaves out an effect or lists one more. A dependency's name in `deps` follows the rule for names, and a release has no `path` dependency.

Publishing appends one line (the file is rewritten whole through a temporary file and a rename, so a reader sees the old or the new file). A version that is there with another hash is refused: a version is never reused. A version that is there with the same hash is published already: the blob is read and hashed and the line compared with it, and a blob that is missing or damaged is an error, not a success. The package is packed and judged before a new registry is made.

The version of a new release is checked against the release before it: the highest version in the index below the new one (so a fix of an older line is compared within its own line). Both public APIs are read from the two archives and compared as `siq semver` compares them: where a caller or an implementor may fail, the version must step into another breaking line (the major; the minor before 1.0; every `0.0.patch` is its own line); what only adds needs a minor step (a patch step before 1.0). A version too small for that is refused, with the items and the lowest version that would do, and nothing is written. `--accept-api` publishes it as it is and prints what it waived. A release before it that cannot be read (a missing or damaged archive, one that disagrees with its index line, a source that does not parse) is an error that `--accept-api` does not waive. A version with no release below it is not compared; releases above it are never looked at. A release, the first one too, has an API that can be read: a source that does not parse is refused. What a body does is not part of the comparison: a `panic` that a `pub` function newly reaches is not seen unless the function promised `!nopanic` (dropping the promise is breaking); `!panic` is inferred and never required in a signature, so writing it or not is no change.

## Archive

```
bytes 0-5   SIQPKG
byte 6      format, 1
byte 7      method: 0 stored; 1 is reserved (raw DEFLATE) and refused by this reader
then        the stream
```

The stream is a list of records `PATH NUL LENGTH NUL BODY` (NUL is a zero byte, LENGTH is decimal digits with no sign and no leading zero, at most nine). The first is `siq.toml`, then the `.sq` files under `src/` sorted by name; a file that a source embeds (`comptime embed`) follows its source as `embed PATH`. Names are relative to the package with `/`; the text of `.sq` files and the manifest has LF line ends whatever the system. The SHA-256 of the stream is the identity of the package (`lockfile.package_hash`, the `dep` hash of `siq.lock`, the blob name): there is one definition, and it equals what the lock has always recorded for a `path` dependency.

Limits (all checked before the bytes they limit are read): 2,000 files, 4,194,304 bytes a file, 16,777,216 bytes of stream, 200 bytes and 12 segments a name. A name is refused when it is empty, absolute, has `..`, `.`, an empty segment, a `:`, a `\`, a NUL or control byte, a Windows device name or a segment of only dots and spaces, or differs from another only by case (of any script: the comparison is of the case foldings, in one normal form) as a file or as a directory above one; the first file must be `siq.toml`; a length that is past the end of the stream is a cut or a lie. A compressed archive is refused: expanding it needs a bounded inflater (`compress.inflate_max`, 9.293), which the pinned seed's library does not have; the method byte is reserved so that nothing else changes when it does.

Pack reads the package as `lockfile.canonical_stream` does and, before it writes, reads its own result back through the same reader, so the archive that pack makes is one that every reader accepts. It refuses a secret-looking name of a file or a directory anywhere in the package directory (`target`, `.git` and `.siq` are skipped; a directory `token` or `tokens` is a module and allowed), a source that is not UTF-8, an embedded file that cannot be read and a path dependency at publish time. Packing twice gives the same bytes (publish checks it). A link (a symbolic link or a junction) in the package directory is refused as well (`fs.is_link`, 7.3b).

## Selection

A requirement `R` of a name means: a release of the breaking line of `R` (its major, or `0.minor` while the major is 0, `0.0.patch` while both are 0) that is at least `R` padded with zeros. A build holds, for each name and line, the smallest release that meets the largest requirement of that line (a requirement is the minimum written in a manifest or an index line). It is found in two steps. First the minimum of each line is raised until nothing raises it further: starting from the root, the release that meets the minimum so far is looked at and its requirements are added; a raise is never taken back, so this ends. Then the build is what is reached from the root through the releases selected: a release that a higher one of its line replaced brings nothing into the build, neither a dependency nor an error. A newer release never enters by itself. The result does not depend on any order. Failures, each only for what the build holds: two lines of one name (the message gives both paths from the root), a requirement above the newest release of its line, a name the registry does not hold (with the nearest names).

## Where things are written

`siq add` writes the dependency in the manifest, `registry` being the directory as the user gave it with `/` for `\`; unpacks every selected release into `.siq/pkg/NAME` after judging the archive; copies the archive into `.siq/cache/HASH.siqpkg`; and writes the lock with the hash of each unpacked tree. It asks nothing of the network.

It happens whole or not at all, and one `siq add` or `siq pkg fetch` at a time works in a package: each holds a lock on `target/siq-pkg.lock`, which the system drops with its process, and another one waits for it (two minutes at most). Every selected archive is read and judged in memory before the first byte is written; then the copies that are replaced are moved to `.siq/old`, and if any later step fails (a write, the hash of an unpacked copy, the resolving of the new manifest, a ceiling that grew) the copies, the cache, `siq.toml` and `siq.lock` are put back as they were. The lock is written for every dependency, so a grant that grew for another one is refused here as `siq lock` refuses it.

A release that replaces the one in the lock (another version, or another archive of the same version) is compared with what the held one declares and uses. The held one is found by its hash: in `.siq/pkg`, in `.siq/cache`, or in a registry. If none has it, what it declared is not known and everything the new one asks for counts as gained; what the root granted is never taken for what a release declared. `.siq/` is a cache: `siq pkg fetch` makes it again from the lock, the cache and the registry, and `siq pkg verify` compares it with all three, embedded files byte for byte, and with a registry the index line with its archive. The copy is compared file by file, extra files too, with the archive in the cache, or with that of the registry when the cache has no whole one. `siq pkg audit` and `siq pkg sbom` read the copy that a build compiles: the audit flags a copy that is not what the lock pins, the bill is refused for one. An audit that is given a registry (`--registry`, `SIQ_REGISTRY`) it cannot read exits 1; when only `siq.toml` names it, or it does not list the release that is held, that is a warning, counted with the others.

`siq pkg unpack FILE --into DIR` writes through no link on the way it is given: every directory named in a relative `DIR` is checked, and of an absolute one those below the working directory, or else the last.

## Decisions

See `docs/design.md` section 8 (the local registry). Open: the signed checksum log (9.131), release statuses (9.133), scopes and the `use` spelling (9.172), `siq update` (9.173, 9.135), the CycloneDX document of `siq sbom` with licences (9.116), HTTP serving (9.175), the bounded compressed method.
