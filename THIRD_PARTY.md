# Third-party sources

What is new here is under the [GNU General Public License, version 3](LICENSE). This page lists what comes from
elsewhere, and whose terms still hold for it.

## The Rust crate `raft`

Copyright the TiKV authors, under the [Apache License 2.0](licenses/raft/LICENSE).

| Files | Follow |
|:--|:--|
| `log/src/lib.rt` | `MemStorage` of `storage`, `Unstable` of `log_unstable` and `RaftLog` of `raft_log` in version 0.7.0: their fields, and what each function does, in the same order |
| `tracker/src/lib.rt` | `Progress`, `Inflights` and `ProgressTracker` of `tracker`, and the majority quorum of `quorum` |
| `raft/src/lib.rt` | `Raft` of `raft`, `RawNode`, `Ready` and `LightReady` of `raw_node`, `Config` of `config`, and the names and fields of the messages of `eraftpb`, which the crate takes from `raft-proto` 0.7.0, of the same authors and license |
| `*/specs/Lib.antt` | The same, as definitions |

The code is new in every file, and the parts listed as missing in the README are left out. `tests/oracle` and
`bench/rust` depend on the crate, and `cargo` downloads it. No copy of it is in this repository.

## Raft

The algorithm is the one of Diego Ongaro and John Ousterhout, *In Search of an Understandable Consensus Algorithm*
(2014), with pre-vote and check quorum from Ongaro's thesis, as the crate has them. No text of them is copied here.
