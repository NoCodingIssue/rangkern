# Native media inspection

```sh
rangkern media info --file /absolute/selected/video.mp4 --json
rangkern mcp serve --media-file /absolute/selected/video.mp4
```

`media.container.info` reads metadata from one launcher-selected file. The media-scoped tool is `rangkern_media_container_info` and requires `arguments: {}`. The host v1 dispatcher and the default and Git-scoped MCP catalogs have no media tool. [MCP profile](MCP_SPEC.md)

## MP4 profile

`mp4_non_fragmented_headers` requires one `ftyp`, one `moov`, one `mvhd`, at least one top-level `mdat`, and at least one `trak` in `moov`. Each track requires one `tkhd` and one `mdia`. Each `mdia` requires one `mdhd` and one `hdlr`. Track IDs must be nonzero and unique. Movie and media timescales must be nonzero. The major-brand allowlist is `isom`, `iso2`–`iso6`, `mp41`, `mp42`, `avc1`, `M4A ` and `M4V `. Compatible brands are skipped. The extension of the selected filename is immaterial.

Standard 32-bit and extended 64-bit box sizes use checked parent-relative boundaries. Size zero is supported for a terminal top-level `mdat`. A `uuid` header reserves its additional 16-byte type field. `mvhd`, `tkhd` and `mdhd` support FullBox versions 0 and 1 with their fixed sizes. `hdlr` supports version 0 with at least its 24-byte fixed prefix. The parser reads only its version, flags and handler type. `tkhd` permits the low four flags. The other inspected FullBoxes require zero flags. Unknown boxes are skipped by checked offsets. [ISO base media file format](https://www.iso.org/obp/ui/en/#iso:std:iso-iec:14496:-12:ed-8:v1:en) · [MP4 file format](https://assets.vde-verlag.de/legaldocs/preview-pdf/info_isoiec14496-14%7Bed3.0%7Den.pdf)

Apple's QuickTime reference describes related atom sizes, containment and timing concepts. MP4 is selected by the profile above. QuickTime-specific layouts and the `qt  ` major brand are unsupported. [Atoms](https://developer.apple.com/documentation/quicktime-file-format/atoms) · [Movie header](https://developer.apple.com/documentation/quicktime-file-format/movie_header_atom) · [Track](https://developer.apple.com/documentation/quicktime-file-format/track_atom) · [Track header](https://developer.apple.com/documentation/quicktime-file-format/track_header_atom)

An encountered `moof` or `mvex` returns `fragmented`. An encountered `cmov`, `rmra`, `rmda`, `pssh` or `sinf` returns `unsupported_layout`. This detects those markers at visited levels only. Compressed movie metadata is never expanded. Sample tables, edit lists, protection information and data-reference boxes inside skipped containers are outside the profile. A successful report cannot establish whether samples are encrypted, local, decodable, or even present. URLs, playlists, external paths, encoded samples and embedded instructions remain opaque.

## Result

One-shot JSON uses schema version 1. Successful inspection exits 0 and contains `status: "ok"`, a `media` object and `error: null`. A rejection exits 2, sets `media: null` and returns a stable error code under `invalid`, `unsupported` or `denied`. MCP adds its usual TextContent and `structuredContent` representations and sets its tool error indicator on rejection.

The `media` object includes the profile, logical `file_bytes`, allowlisted `major_brand`, exact `movie_timescale` and `movie_duration_ticks`, integer `movie_duration_ms`, track totals, and `metadata_bytes_read`. All-ones duration sentinels become null. Milliseconds are truncated toward zero, using a wider intermediate. An out-of-range millisecond value becomes null while the known tick count is retained. Integer fields may exceed JavaScript's exact numeric range. `video_tracks` counts `vide` handlers, `audio_tracks` counts `soun`, and `other_tracks` counts the remaining nonzero handlers. The report describes declarations in movie and track headers. Decoded playback duration, dimensions, codec, rate, channels, author tags and other embedded text are outside the schema.

| Status | Errors |
| --- | --- |
| `invalid` | `invalid_arguments`, `invalid_box`, `missing_box`, `duplicate_box`, `invalid_timescale`, `invalid_track` |
| `unsupported` | `scope_unavailable`, `unsupported_brand`, `unsupported_version`, `unsupported_layout`, `fragmented` |
| `denied` | `file_denied`, `unsafe_entry`, `file_too_large`, `file_changed`, `file_unreadable`, `read_limit`, `box_limit`, `track_limit` |

## Work and authorization

| Limit | Value |
| --- | ---: |
| Logical size of selected file | 64 GiB |
| Cumulative bytes requested by positioned reads | 64 KiB |
| Visited boxes | 4,096 |
| Inspected depth | 4, from top-level boxes through `mdia` children |
| Tracks | 32 |
| Serialized media output budget | 16 KiB, satisfied by the fixed scalar schema and bounded JSON-RPC envelope |

The 64 KiB read budget is tighter than the suggested 1 MiB because the parser consumes only box headers and fixed field prefixes. The box counter is enforced independently. A fixed call structure limits inspected depth. Unexpected known boxes in inspected parents fail. Nesting inside opaque boxes is unexamined. Reads use stack arrays and carry no allocation derived from a declared box size. `metadata_bytes_read` counts bytes returned to the parser on success, including headers. Bytes skipped are the difference from logical file size. OS caching and readahead are outside that count. The parser performs no memory mapping and establishes no hard I/O deadline.

The launcher supplies an absolute filename. Rangkern opens ancestry and the leaf using no-follow, read-only descriptor operations. It rejects parent traversal, symlinks, multiply linked leaves, non-regular leaves and an unexpected device transition from the opened parent to the leaf. It holds the descriptor for the inspection or MCP session and compares the descriptor's device, inode, size, change time and modification time around each scan. It also checks that the descriptor is singly linked before and after inspection. The session follows a rename of the original file while it remains singly linked. Replacing the former pathname does not redirect the descriptor. Unlinking the original file or adding a hardlink is rejected at inspection. Same-file edits between requests can be reflected in results. Concurrent mutation checks are best effort. The process retains its ordinary OS permissions. [Security details](SECURITY.md)
