---
name: raft-rattle
description: "Use raft-rattle, the consensus core of TiKV's raft crate for Rattle, with every function proved to follow its definition and theorems about one node. Use when Rattle code (.rt files) runs Raft nodes (RawNode: tick, step, propose, ready, advance), replicates a log over a cluster of voters with MemStorage, ports Rust code that uses the `raft` crate, or when a proof has to say what a node does with any message: its term, vote, commit index or log."
license: GPL-3.0-only
---

# raft-rattle

The core of one node of `raft` 0.7.0: elections with pre-vote and check quorum, append and heartbeat messages and their
answers, commit by a majority, `RawNode` with `Ready` and `LightReady`, and `MemStorage`. Every public function has a
contract that is an equation with a definition, so your own proofs can build on it, and `raft/lemmas` has theorems about
what one node does with any message, and election safety for a cluster of them (`Rattle.raft.specs.Lemmas.Elections`).
There are no snapshots, configuration changes, learners, read index or leader transfer.

## Set up

Rattle builds on x86-64 Linux only. On another system, work in a Linux machine that has a built checkout of
[Rattle](https://github.com/anthropics/rattle). This library is proved with Rattle's commit `3237c1496`.

1. Look for a checkout of `raft-rattle`. If there is none, clone `https://github.com/jiayaoqijia/raft-rattle.git`
   beside the project.
2. Add this to the project's `MODULE.bazel`, with the real paths. Every module has to use the same `rattle`.

   ```starlark
   bazel_dep(name = "rattle")
   local_path_override(module_name = "rattle", path = "../rattle/rattle")

   bazel_dep(name = "raft_rattle")
   local_path_override(module_name = "raft_rattle", path = "../raft-rattle")
   ```

3. Add `"@raft_rattle//raft"` and `"@raft_rattle//log"` to the `deps` of the target in `BUILD.bazel`, beside
   `"@rattle//library/std"`.

[`example`](../../example) runs three nodes in memory to two committed entries, and has a function with a contract
whose proof cites the theorems. Copy from it, since every build of the library checks it.

## Run a node

```rattle
use log::MemStorage;
use raft::{Config, Message, RawNode};

let mut c = Config::new(id);
c.election_tick = 10;
c.heartbeat_tick = 3;
c.pre_vote = true;
let mut node = RawNode::new(&c, MemStorage::new_with_conf_state(voters.clone()))?;   // ConfigInvalid
```

Then, in a loop:

1. `node.tick()` on each tick of your clock, `node.step(&m)` for each message from a peer, `node.propose(context,
   data)` for each new entry (`ProposalDropped` with no leader), `node.campaign()` to start an election now.
2. When `node.has_ready()`, take `let mut rd = node.ready();` and, in this order: send `rd.take_messages()`; store
   `rd.entries()` with `node.mut_store().append(..)` and `rd.hs()` with `set_hardstate`; apply
   `rd.committed_entries()`; send `rd.take_persisted_messages()`; then `let mut light = node.advance(rd);`, send
   `light.take_messages()`, apply `light.committed_entries()`, and call `node.advance_apply()`.

- Messages are plain structs (`raft::Message`, with the crate's fields), and data and context are `Vec<u8>`.
- `step` gives `StepLocalMsg` for a message that a node makes for itself, and `StepPeerNotFound` for an answer from a
  node that isn't a voter.
- The voters are fixed when the store is made. A node that falls behind the leader's log is caught up by appends,
  since there are no snapshots.
- Read the node with `node.raft()`: `term()`, `vote()`, `state()`, `leader_id()`, `raft_log()` (whose `committed`,
  `applied` and `last_index()` are public).

## Prove with it

`Rattle.raft.specs` has the definitions; a proof sees a node as the record `Node`, its `raft` as `Raft`, and a message
as `Message`, with the same fields.

| After | The fact is |
|:--|:--|
| `node.step(&m)` | `(node.new, result) ≡ node_step node.old m.now` |
| `node.tick()` | `(node.new, result) ≡ node_tick node.old` |
| `node.propose(c, d)` | `(node.new, result) ≡ node_propose node.old c d` |
| `node.ready()`, `node.advance(rd)` | `(node.new, result) ≡ ready node.old`, `≡ advance node.old rd` |
| `raft.step(&m)` | `(raft.new, result) ≡ step raft.old m.now` |

Don't unfold `step`, which is long. Cite the theorems of `Rattle.raft.specs.Lemmas`:

- `Terms`: `step-tv`, `tick-tv`, with `tv r s` (term not lower; same term keeps a vote). `tv-trans` chains them.
- `Logs`: `step-cl`, `tick-cl`, with `cl r s` (commit index not lower; stays within the log). `cl-trans` chains them.
- `Leaders`: `step-kp`, with `kp r s` (a leader in the same term keeps every entry), and `tv-le`.
- `Commits`: `leader-commits` for `maybe_commit_raft`, `follower-keeps` for `maybe_append`.

They need the term, and the message's term and index, to be at most `most` (2 ^ 64 − 1). A field of a node has no
such fact by itself: read it into a `u64` first, as `deliver` in [`example/src/main.rt`](../../example/src/main.rt)
does with `n.raft().term()`, and the read's `range` fact gives the bound. `node_step` steps the node's `Raft` or
leaves the node as it is; [`example/proofs/Lib.antt`](../../example/proofs/Lib.antt) lifts the theorems to it.

## Check your work

- `bazel run //PACKAGE:NAME.dev` lists open goals in seconds to minutes, but gives no verdict. Only `bazel build` with
  exit status 0 does.
- The first build also checks Rattle's standard library, which takes about half an hour on 8 cores.
- If a goal stays open, strengthen an invariant or add a lemma. Don't weaken a contract, and don't use `unproved`,
  `proved = False` or an axiom, because then the proof says nothing.
- Rattle's own `rattle` and `antt` skills explain contracts, invariants and tactics.

## License

The library is under GPL-3.0. Tell the user if their project isn't under a compatible license, because a program that
contains the library can then not be distributed.
