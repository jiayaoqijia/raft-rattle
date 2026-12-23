<p align="center">
  <img src="docs/logo.svg" width="112" alt="" />
</p>

<h1 align="center">raft-rattle</h1>

<p align="center">
  <strong>The consensus core of one Raft node, proved to follow its definition, with theorems that hold for every message it can get</strong>
  <br />
  The Rust crate <a href="https://github.com/tikv/raft-rs"><code>raft</code></a> of TiKV, rewritten in <a href="https://github.com/anthropics/rattle">Rattle</a>: elections with pre-vote, log replication, commit, <code>RawNode</code> and <code>MemStorage</code>
</p>

<p align="center">
  <a href="#formal-verification"><img src="https://img.shields.io/badge/proofs-machine--checked-brightgreen" alt="proofs: machine-checked" /></a>
  <img src="https://img.shields.io/badge/unsafe-none-brightgreen" alt="unsafe: none" />
  <img src="https://img.shields.io/badge/axioms-none-brightgreen" alt="axioms: none" />
  <a href="#tests"><img src="https://img.shields.io/badge/tested%20against%20raft%200.7.0-5k%20scripts%2C%202.1M%20steps-blue" alt="tested against raft 0.7.0: 5k scripts, 2.1M steps" /></a>
  <a href="#security"><img src="https://img.shields.io/badge/status-research%2C%20unaudited-orange" alt="status: research, unaudited" /></a>
</p>

<p align="center">
  <a href="https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56"><img src="https://img.shields.io/badge/Rattle-3237c1496-blue?logo=anthropic&amp;logoColor=white" alt="Rattle: 3237c1496" /></a>
  <a href="https://github.com/tikv/raft-rs"><img src="https://img.shields.io/badge/port%20of-raft-dea584?logo=rust&amp;logoColor=white" alt="port of: raft" /></a>
  <img src="https://img.shields.io/badge/platform-x86--64%20Linux-555555?logo=linux&amp;logoColor=white" alt="platform: x86-64 Linux" />
  <a href="#use-it-with-an-ai-model"><img src="https://img.shields.io/badge/AI%20skill-included-d97757?logo=claude&amp;logoColor=white" alt="AI skill: included" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-a42e2b?logo=gnu&amp;logoColor=white" alt="license: GPL-3.0" /></a>
</p>

<p align="center">
  <a href="#quickstart">Quickstart</a> &middot;
  <a href="#formal-verification">Formal verification</a> &middot;
  <a href="#what-it-took">What it took</a> &middot;
  <a href="#api">API</a> &middot;
  <a href="#tests">Tests</a> &middot;
  <a href="#benchmarks">Benchmarks</a> &middot;
  <a href="#use-it-with-an-ai-model">AI skill</a> &middot;
  <a href="#faq">FAQ</a>
</p>

---

> [!WARNING]
> **This is a research project, and it isn't ready for production.** Rattle is itself a research preview, and
> nobody has audited this code for security. The interface may change without notice.

> [!IMPORTANT]
> **Proved:** every public function of `RawNode`, `Raft`, `Ready`, `RaftLog`, `MemStorage`, `Unstable` and the progress
> tracker gives the result and the new state that its definition gives, for every input. The definitions follow
> `raft` 0.7.0 function by function. Over them, for one node and whatever messages and ticks come: its term never
> falls; in one term it votes for one candidate at most; its commit index never falls, and once within the log it
> stays within it; a leader that stays leader in its term keeps every entry of its log; a leader commits an index only
> when a majority have it and its entry is of the leader's term; and a follower that takes entries keeps every one
> before the first that conflicts.
> **Tested, not proved:** that the definitions say what the crate does. 5,000 random scripts over clusters of 3 to 5
> nodes, with a network that loses, repeats and reorders messages that a node can write, agree with the crate's in all
> 2,241,739 steps.
> **Proved for a cluster, over the definitions:** election safety, that no term ever has two leaders, for any number
> of nodes and a network that loses, repeats and reorders messages, with the premises [below](#a-cluster).
> **Not proved:** log matching and leader completeness; restarts are not modelled.
> **Missing:** snapshots and log compaction, configuration changes (simple and joint) and learners, read index, leader
> transfer, priority, batching and size limits, asynchronous storage and the logger. The
> [whole list](#what-is-missing) is below.
> **Limits:** 1.9 to 3.9 times faster than the crate in three measured operations, where it does less, see
> [Benchmarks](#benchmarks). A node's numbers stop at 2 ^ 64 − 1: at that term it campaigns no more.

`raft` is the Raft library of TiKV. It has no I/O: a program gives each node its ticks and messages, and the node says,
in a `Ready`, what to store and what to send. This port has that core for a cluster of voters, with `MemStorage`.
These lines of [`example/src/main.rt`](example/src/main.rt) take three nodes from an election to two committed
entries, and `deliver` gives each node its messages:

```rust
/// Steps `m` into node `n`. Whatever it is, the term does not fall, nor does the commit index, and a node that has
/// voted keeps its vote in its term.
#[total]
pub fn deliver(n: &mut RawNode, m: &Message) -> Result<(), Error>
    ensures term { n.old.raft.term ≤ n.new.raft.term }
    ensures commit { n.old.raft.raft_log.committed ≤ n.new.raft.raft_log.committed }
    ensures vote { n.new.raft.term ≡ n.old.raft.term → n.old.raft.vote ≢ 0 → n.new.raft.vote ≡ n.old.raft.vote }
{
    // The term and the vote as u64, which gives the proof their bounds.
    let _ = (n.raft().term(), m.term, m.index);
    n.step(m)
}
```

```rust
    if let Some(first) = nodes.get_mut(0) {
        let _ = first.campaign();
    }
    settle(&mut nodes, &mut net);
    if let Some(first) = nodes.get_mut(0) {
        let _ = first.propose(Vec::new(), b"x = 1".to_vec());
        let _ = first.propose(Vec::new(), b"y = 2".to_vec());
    }
    settle(&mut nodes, &mut net);
```

`settle` runs a ready cycle on each node, storing what it asks for and putting its messages on the network, and
delivers them until the network is quiet. The three contracts of `deliver` are proved from the library's theorems, in
[`example/proofs/Lib.antt`](example/proofs/Lib.antt). The example prints:

```text
node 1: leader in term 1, leader 1, last index 3, committed 3, applied 3
node 2: follower in term 1, leader 1, last index 3, committed 3, applied 3
node 3: follower in term 1, leader 1, last index 3, committed 3, applied 3
```

| Claim | Status |
|:--|:--|
| Each public function gives the result and the new state that its definition gives, for every input | **Proved** |
| Whatever message or tick comes, a node's term never falls, and in one term it votes for one candidate at most | **Proved** |
| Whatever message or tick comes, the commit index never falls, and once within the log it stays within it | **Proved** |
| A leader that stays leader in its term keeps every entry of its log, whatever message or tick comes | **Proved** |
| A leader commits an index only when a majority have it, and only if its entry is of the leader's term | **Proved**, of `maybe_commit` |
| A follower that takes entries keeps every entry before the first that conflicts | **Proved**, of `maybe_append` |
| No function panics or runs forever | **Proved** (`#[total]`) |
| No program built here has undefined behaviour, whatever comes in | **Proved** |
| The definitions do what the crate does | **Tested**: 5,000 scripts, 2,241,739 steps |
| No term of a cluster ever has two leaders, whatever the network does but forge a granted vote | **Proved**, over the definitions |
| Logs match, a leader has every committed entry, a node that restarts keeps its promises | **No claim** |
| Speed | **Measured**: 1.9 to 3.9 times faster than Rust, doing less, see [Benchmarks](#benchmarks) |

## Features

- **Elections**: campaigns on the election timeout, randomized between the minimum and the maximum, pre-vote, check
  quorum and the leader lease that it gives, and the crate's rules for granting a vote.
- **Replication**: append and heartbeat messages and their answers, probe and replicate states of each follower's
  progress, a window of messages in flight, the crate's way of finding where logs differ from a rejection's hint, and
  commit by a majority of voters.
- **`RawNode`**: `tick`, `campaign`, `propose`, `step`, `has_ready`, `ready`, `advance`, `advance_append` and
  `advance_apply`, with the crate's `Ready` and `LightReady`: soft and hard state, entries to store, entries to apply,
  and messages to send before and after storing.
- **`MemStorage`**, `RaftLog` and `Unstable`, as in the crate.
- No `unsafe`, no axioms, no dependencies but Rattle's standard library.

## Quickstart

You need x86-64 Linux with AVX2, gcc, Python 3, Git, Rust with Cargo, and
[Bazelisk](https://bazel.build/install/bazelisk), installed as `bazel`. Rattle has no package manager and no binary
release, so the first lines build its compiler from source. That takes four to six hours, needs
[rustup](https://rustup.rs) and 32 GiB of memory, and has to be done once. Rattle's
[README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md#building-from-source)
says more. Then the lines below check every proof, run the example, and compare with the Rust crate, which Cargo
fetches.

```bash
# Rattle, at the commit that this repository is proved with
git clone https://github.com/anthropics/rattle.git
git -C rattle checkout 3237c1496
(cd rattle/antt && rustup target add x86_64-unknown-linux-musl)
(cd rattle/rattle && ./bootstrap.sh)

# This repository, beside it: every proof, then the example
git clone https://github.com/jiayaoqijia/raft-rattle.git
cd raft-rattle
bazel build //...
bazel-bin/example/example

# Scripts run through clusters of the crate's nodes, then here
mkdir -p build
cargo run --locked --release --manifest-path tests/oracle/Cargo.toml -- 5000 > build/cases.txt
bazel-bin/tests/cluster_test/cluster_test build/cases.txt

# The benchmark, here and with the Rust crate
bazel-bin/bench/bench
cargo run --locked --release --manifest-path bench/rust/Cargo.toml
```

The first build also checks the proofs of Rattle's standard library, which takes about a quarter of an hour on 32
cores, and then this repository's own. The file of cases comes to about 130 MB.

### In your own project

Add this to your `MODULE.bazel`, with the real paths:

```starlark
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "../rattle/rattle")

bazel_dep(name = "raft_rattle")
local_path_override(module_name = "raft_rattle", path = "../raft-rattle")
```

Then put `"@raft_rattle//raft"` and `"@raft_rattle//log"` in a target's `deps`, beside `"@rattle//library/std"`.

## Formal verification

`bazel build` checks the proof of every contract, and makes no executable if one fails. Each contract is an equation
with a definition in [`raft/specs/Lib.antt`](raft/specs/Lib.antt), [`log/specs/Lib.antt`](log/specs/Lib.antt) or
[`tracker/specs/Lib.antt`](tracker/specs/Lib.antt), which follow the crate's code function by function. This is the
contract of `step`, which takes one message:

```rust
pub fn step(&mut self, m: &Message) -> Result<(), Error>
    ensures { (self.new, result) ≡ specs.step self.old m.now }
```

A definition that follows the code can follow its mistakes, so the theorems in [`raft/lemmas`](raft/lemmas) say what
the definitions mean, in terms of Raft's rules rather than of how the code is written. `tv r s` says that `s` may come
after `r`: a higher term, or the same term with the vote that `r` had, if it had one. `cl r s` says that the commit
index did not fall, and that if it was at most the last index of the log, it still is:

```
pub step-tv : (r : Raft) (m : Message) → r.term ≤ most → m.term ≤ most → tv r (step r m).0 ≡ true
pub tick-tv : (r : Raft) → r.term ≤ most → tv r (tick r).0 ≡ true
pub step-cl : (r : Raft) (m : Message) → m.index ≤ most → cl r (step r m).0 ≡ true
pub tick-cl : (r : Raft) → cl r (tick r).0 ≡ true
```

`most` is 2 ^ 64 − 1, which every `u64` meets. `kp r s` says that the log of `s` is at least as long as that of `r`,
and has the same term at every index of it, so that no entry was removed or replaced:

```
pub step-kp : (r : Raft) (m : Message) → r.state ≡ Leader → (step r m).0.term ≡ r.term → r.term ≤ most → m.term ≤ most →
  last_index r.raft_log < most → kp r (step r m).0
pub tick-kp : (r : Raft) → r.state ≡ Leader → kp r (tick r).0
```

The other two are about the functions that change a log. `maybe_commit_raft` is how a leader commits, and
`maybe_append` is how a follower takes a leader's entries:

```
pub leader-commits : (r : Raft) → (maybe_commit_raft r).1 ≡ true → 0 < voters r → 0 < r.term →
  (r.raft_log.committed < (maybe_commit_raft r).0.raft_log.committed)
  × (match_term r.raft_log (maybe_commit_raft r).0.raft_log.committed r.term ≡ true)
  × (majority (voters r) ≤ acked_count r.prs.progress (maybe_commit_raft r).0.raft_log.committed)

pub follower-keeps : (l : Log) (idx t committed : ℕ) (ents : List Entry) (i : ℕ) → idx ≤ most → i ≤ last_index l →
  (find_conflict l ents ≡ 0) ⊎ (i < find_conflict l ents) →
  term (maybe_append l idx t committed ents).0 i ≡ term l i
```

```mermaid
flowchart LR
    src["<b>src</b><br/>code with contracts"] --> rattle["<b>rattle</b><br/>the compiler"]
    specs["<b>specs</b><br/>the definitions"] --> rattle
    rattle --> goals["proof goals"]
    goals --> antt{"<b>AnTT</b><br/>the proof checker"}
    proofs["<b>proofs</b><br/>invariants and lemmas"] --> antt
    lemmas["<b>lemmas</b><br/>theorems about<br/>the definitions"] --> antt
    antt -- "each goal is proved" --> exe["x86-64 executable"]
    antt -- "a goal is open" --> stop["no executable"]
    classDef good fill:#d3f9d8,stroke:#2b8a3e,color:#1b1b1b
    classDef bad fill:#ffe3e3,stroke:#c92a2a,color:#1b1b1b
    class exe good
    class stop bad
```

### What is proved

| Package | Contract of each public function |
|:--|:--|
| `log` | `MemStorage`: `new`, `new_with_conf_state`, `initial_state`, `append`, `set_hardstate`, `hard_state`, `term`, `entries`, `first_index`, `last_index`. `Unstable` and `RaftLog`: `term`, `match_term`, `find_conflict`, `find_conflict_by_term`, `maybe_append`, `append`, `commit_to`, `maybe_commit`, `applied_to`, `stable_entries`, `is_up_to_date`, `next_entries_since`, `commit_info` and the others |
| `tracker` | `Progress`: `maybe_update`, `maybe_decr_to`, `become_probe`, `become_replicate`, `is_paused`, `update_committed`; `Inflights`: `add`, `free_to`, `full`; the tracker's votes and quorum: `maximal_committed_index`, `record_vote`, `tally_votes`, `quorum_recently_active` |
| `raft` | `Raft`: `step`, `tick`, the `become_*` functions, `campaign`, `poll`, the handlers of each message, `maybe_commit`, `send_append`, `bcast_append`, `bcast_heartbeat`; `RawNode`: `new`, `tick`, `campaign`, `propose`, `step`, `has_ready`, `ready`, `advance`, `advance_append`, `advance_apply`, `advance_apply_to`; `Ready` and `LightReady`; `Config::validate` |
| `raft/lemmas` | The six theorems above, for one node, and election safety for a cluster, over the definitions |

Every program that Bazel builds here, which are the example, the cluster test and the benchmark, is proved to have no
undefined behaviour: no read or write out of bounds, whatever comes in, and no use of freed or uninitialised memory.
[SOUNDNESS.md](SOUNDNESS.md) says exactly what that covers, and what the theorems assume.

### What the proofs rest on

- **The definitions** in each `specs` folder. They follow the crate's code, and where it and the Raft paper differ
  they follow the crate. The theorems check them against Raft's rules.
- **The contracts.** A proof shows that the code does what they say, not that they say what you want.
- **AnTT**, which checks the proofs, **Rattle's front end**, the **machine model** of x86-64 and Linux, and **the
  build**: Rattle's executable, Bazel and its caches. [SOUNDNESS.md](SOUNDNESS.md) has the details.

## A cluster

[`Elections.antt`](raft/lemmas/Elections.antt) models a cluster on the definitions alone, with no code, and proves that
no term ever has two leaders:

```
pub one-leader : (ps : List ℕ) (w : World) (acts : List Act) (c1 c2 t : ℕ) → fresh ps w → 1 ≤ length ps →
  has2 (run w acts).elected c1 t ≡ true → has2 (run w acts).elected c2 t ≡ true → c1 ≡ c2
```

`elected` records each node that is a leader after one of its moves, with its term, so the theorem covers every
leader there ever was, not only those of the moment. `one-leader-now` says it of two nodes that lead at once. The
model is this:

- **The cluster.** The node at index `k` has id `k + 1`. `fresh ps w` says that at the start each node is a follower
  that has not voted, with a term of at most 2 ^ 64 − 1, nothing to send, and the voters `ps`, the same for all; there
  is at least one voter. Nothing else about a node is assumed, and the voters need not be the nodes.
- **The moves.** A run is any list of moves, in any order: a tick of any node; the delivery of any message that was
  ever sent, as often as wanted, so that messages may be lost, repeated and reordered; or the delivery of any message
  from outside, with any fields, except a granted vote (a `MsgRequestVoteResponse` that does not reject). A message
  goes to the node its `to` names, if there is one, and one whose term is above 2 ^ 64 − 1 is dropped, as no `u64`
  holds it. After each move, what the node sent goes to the network, as `ready` hands it over.
- **What is not modelled.** Restarts: a node never loses its term, its vote or anything else, so the model says
  nothing of a node that comes back from storage, and the code saves its term and vote in `HardState` for that.
  Storage and the application of entries (`ready`, `advance`) are not moves of the model. Nor is a change of the
  voters.

The proof keeps, as ghosts, each vote that a node holds after a move. In one term each node holds one vote at most, by
`step-tv` and `tick-tv`. Each granted vote in the network was so held, by [`Votes.antt`](raft/lemmas/Votes.antt): each
granted vote that a step sends goes to the node it now votes for, in its term. A candidate counts only such
votes and its own, and a leader had a majority of them. Two majorities of the same voters share a voter, who voted
for one candidate in that term.

The build checks this proof with the rest. With the conclusion changed to `c1 ≡ suc c2`, the build fails, as
[`evidence/controls.tsv`](evidence/controls.tsv) records.

## What it took

Lines, without comments and blank ones:

| Package | Code | Contracts and specification | Proofs |
|:--|--:|--:|--:|
| `log` | 534 | 276 | 61 |
| `tracker` | 351 | 192 | 66 |
| `raft` | 1,536 | 854 | 122 |
| `raft/lemmas`, the theorems | | | 2,555 |
| **Total** | **2,421** | **1,322** | **2,804** |

The contracts went through because the code is many small functions, each the size of one helper of its definition:
`after_update`, `accept_at`, `after_reject`, `poll_as_candidate`, `follow_higher`, `lower_term` and a hundred more,
and loops over the voters are written as recursions with fuel in the definitions. The default tactic then proves each
function alone. The theorems are lemmas by cases over the message's type and the node's role, one for each helper
of `step`: about forty say that a helper leaves the term, the vote or the log alone, and the rest follow the few that
change them, such as `reset`, `handle_vote`, `maybe_append` and `append`.

## Design

```mermaid
flowchart LR
    prog["<b>your program</b><br/>clock, network, disk"] -- "tick, step, propose" --> node
    subgraph node ["RawNode"]
        raft["<b>Raft</b><br/>step: by term,<br/>then by role"] --- log["<b>RaftLog</b><br/>Unstable, MemStorage"]
        raft --- prs["<b>tracker</b><br/>progress, votes,<br/>quorum"]
    end
    node -- "ready: entries to store,<br/>messages, committed entries" --> prog
    prog -- "advance" --> node
```

`step` first compares the message's term with the node's. A higher term makes the node a follower, unless it is a
vote request inside a leader's lease, or a pre-vote; a lower term gets an answer only in the cases where the crate
gives one. Then the message goes by its type and the node's role: a leader takes proposals, answers to its appends
and heartbeats, and its own beat and quorum checks; a candidate counts votes; a follower takes appends and heartbeats.
`tick` counts toward the election or the heartbeat timeout and steps the message that it makes when one is reached.
What a node sends collects in `msgs` until `ready` hands it over. `ready` gives what changed since the last one, and
`advance` records that the program stored it, so that the node can answer, apply and send what waited for that.

## API

| Item | What it does |
|:--|:--|
| `Config::new(id)` | A configuration with the crate's defaults; set `election_tick`, `heartbeat_tick`, `pre_vote`, `check_quorum`, `max_inflight_msgs`, `min_election_tick`, `max_election_tick` and `applied` |
| `MemStorage::new_with_conf_state(voters)` | A store whose cluster is these voters |
| `RawNode::new(&config, store)` | A node, or `ConfigInvalid` |
| `node.tick()` | One tick of the clock; true if it stepped a message |
| `node.campaign()` | Starts an election, or a pre-vote with `pre_vote` set |
| `node.propose(context, data)` | Proposes an entry; `ProposalDropped` with no leader to take it |
| `node.step(&message)` | Takes a message from another node; `StepLocalMsg` for one that a node makes for itself, `StepPeerNotFound` for an answer from a node that isn't a voter |
| `node.has_ready()`, `node.ready()` | Whether there is something to store, send or apply, and a `Ready` with it |
| `rd.ss()`, `hs()`, `entries()`, `committed_entries()`, `take_messages()`, `take_persisted_messages()`, `must_sync()` | As in the crate |
| `node.advance(rd)`, `advance_append(rd)`, `advance_apply()`, `advance_apply_to(index)` | As in the crate; the first two give a `LightReady` |
| `node.raft()`, `node.store()`, `node.mut_store()` | The node's `Raft`, and its storage |
| `raft.term()`, `vote()`, `state()`, `leader_id()`, `raft_log()` | As the crate's fields |
| `Message`, `MessageType`, `Entry`, `HardState`, `SoftState`, `StateRole` | Plain structs and enums with the crate's names and fields |

### What is missing

- Snapshots, log compaction and `MsgSnapshot`; a node that is too far behind can't be caught up by one.
- Configuration changes, simple and joint, and learners. The voters are fixed when the store is made.
- Read index, leader transfer and `MsgTimeoutNow`, priority, `MsgUnreachable` and `MsgSnapStatus`.
- Batched appends, `skip_bcast_commit`, group commit, the limits on message, entry and uncommitted sizes, and
  `max_committed_size_per_ready`.
- Asynchronous fetching of entries from storage, and storage other than `MemStorage`.
- The logger, the protobuf codec, and `RawNode::with_default_logger`.

### How it differs

- Messages and entries are plain structs; data and context are `Vec<u8>`. `step` borrows the message.
- The randomized election timeout comes from a generator in each node, seeded from its id, where the crate uses the
  thread's random generator. With `max_election_tick = min_election_tick + 1`, as the tests set it, both are the
  minimum.
- Indexes and terms add with saturation at 2 ^ 64 − 1. A node at that term does not campaign.
- Errors are one enum, `Error`, with the crate's names for the cases that this core can give.
- No message stops the program. What no correct node sends, such as a commit index past the end of the log in a
  heartbeat or a vote request of term 0, is left out of account. The comparison with the crate sends only messages
  that a node can write.

## Use it with an AI model

[`skills/raft-rattle`](skills/raft-rattle/SKILL.md) is a skill for Claude Code and other tools that read
[Agent Skills](https://agentskills.io). It tells the model how to add the library to a project, how to run a node, what
each function promises, and which theorems a proof can cite. In Claude Code:

```
/plugin marketplace add jiayaoqijia/raft-rattle
/plugin install raft-rattle@raft-rattle
```

Or copy the folder into your tool's folder of skills:

```bash
cp -r skills/raft-rattle ~/.claude/skills/
```

Then ask for what you need, for example:

> Write a replicated counter over three raft-rattle nodes and a simulated network, and prove that a node's applied
> index never falls.

Rattle's own [two skills](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/skills)
help with the language and its proofs, so install them too.

## Layout

```
log/                MemStorage, Unstable and RaftLog: src, specs, proofs
tracker/            Progress, Inflights, and the tracker's votes and quorum
raft/               Raft, RawNode, Ready; raft/lemmas has the theorems, for one node and a cluster
example/            the three nodes above
tests/oracle/       runs random scripts through clusters of raft 0.7.0, and writes each step with its answers
tests/cluster_test/ replays each script here and compares
bench/              the benchmark, and bench/rust for the crate
evidence/           the planted bugs
```

## Tests

The [oracle](tests/oracle/src/main.rs) runs random scripts through clusters of 3 to 5 `RawNode`s of the crate, with
random election and heartbeat timeouts, windows of messages in flight, and pre-vote and check quorum on or off. A step
is a tick, a campaign, a proposal, a full ready cycle that stores what it asks and puts its messages on the network,
or the network delivering, repeating or losing one message, in any order. In half the scripts, one step in a hundred
also gives a node a message with random fields that no node of the cluster wrote. The oracle writes every answer,
every message, every ready and each node after its step. The [cluster test](tests/cluster_test/src/main.rs) replays
each script through this library's nodes and compares all of it.

On Linux, from a fresh clone:

```
5000 cases, 2241739 steps, 689152 messages, 270268 readies, 182399 steps on a leader
the highest commit index is 52
2241739 steps passed, 0 failed
```

The scripts reach 5,864 elections won and 4,446 leaders stepping down, 58,558 pre-votes granted and 47,736 refused,
38,873 votes granted and 39,680 refused, 8,668 rejected appends, terms up to 36 and commits up to index 52.
[`coverage.py`](tests/oracle/coverage.py) counts them. Changing one field of one expected message makes the test
fail.

### Planted bugs

A contract that is too weak can still be proved. So bugs were planted in the library, one at a time, and the build had
to refuse each with a goal of a contract left open. Of 26 bugs, 23 were refused that way, among them one in each of
`RawNode`'s `tick`, `step`, `propose`, `ready` and `advance`, and one that makes `step` always fail. The other three
were refused too, but at a loop invariant or by `grind`, so they are not counted. A harmless change beside them, which
only names two bounds, was accepted. [`evidence/controls.tsv`](evidence/controls.tsv) lists each
change and the goal that stayed open.

## Benchmarks

Time per operation, and the lower the better. `Rust` is `raft` 0.7.0, compiled by rustc 1.97 with LTO. Rattle always
assumes a processor with AVX2, and the last column lets rustc assume it too.

| Operation | This crate | Rust | Rust with AVX2 |
|:--|--:|--:|--:|
| Elect a leader of three | 4,082 ns | 15,883 ns | 16,277 ns |
| Commit an entry of 100 bytes in three | 2,429.0 ns | 4,713.4 ns | 4,644.4 ns |
| A follower takes a heartbeat | 105.6 ns | 218.8 ns | 210.0 ns |

Each program keeps the best of ten rounds, and each number is the best of three such runs, on an x86-64 Linux machine
shared with other work. The crate's node does more in the same calls: it logs through `slog`, to a logger that drops
everything here, and it handles configuration changes, read requests and snapshots, which this port leaves out. So the
numbers compare the two as a program uses them, not the same work.

## FAQ

### Can I run a cluster with this?

Yes, of voters whose set doesn't change: give each node its ticks and messages, and store and send what its ready
holds, as the example does. Mind what is missing above, above all snapshots.

### Why is only election safety proved of a cluster?

Because it rests on the votes alone, and the votes are what a node's step is proved to handle. Log matching and leader
completeness rest on every log of the cluster and every append in its network, and are not proved here. See
[A cluster](#a-cluster) for what election safety assumes.

[UmutVci/rattle-raft](https://github.com/UmutVci/rattle-raft), written from the Raft paper and not from this crate,
proves election safety, log matching, leader completeness and state machine safety in Rattle for a simulated cluster
of three nodes, with crashes and restarts, by its own page. What this repository adds for election safety is a cluster
of any number of nodes, over the definitions that follow TiKV's crate, and a network that also lets in messages from
outside. For the other properties, start there.

### Is it ready for production?

No. See the warning at the top, and [SECURITY.md](SECURITY.md).

### Can I use it from Rust or C?

Not directly. Rattle builds Rattle programs. A Rust program can keep using `raft`.

### Why is there no CI badge?

Checking the proofs needs a large Linux machine, so there is no CI. The quickstart is what a reviewer runs.

## Security

Please report security problems privately, as [SECURITY.md](SECURITY.md) says, and not in a public issue. RustSec
lists no advisories for the crate `raft`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License and credits

GPL-3.0-only, see [LICENSE](LICENSE). The crate `raft` is by the TiKV authors, under the Apache License 2.0.
[THIRD_PARTY.md](THIRD_PARTY.md) lists what this port follows from it. Raft is by Diego Ongaro and John Ousterhout.
Rattle is by Anthropic.
