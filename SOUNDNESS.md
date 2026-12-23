# What the proofs show

Rattle checks a proof about each program that it builds. This page says what the proofs here claim, what they rest on
and what they leave open. Rattle's own [threat
model](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md)
has the details.

## What is proved

**Each public function gives the result and the new state that its definition says, for every input.** The definitions
are in the `specs/Lib.antt` of `raft`, `log` and `tracker`, and they follow `raft` 0.7.0 function by function. Each
contract is an equation, so it leaves no case open: every message a peer can send, every tick, every proposal and every
ready cycle.

**Whatever message or tick comes, one node keeps Raft's promises.** [`raft/lemmas`](raft/lemmas) proves these of the
definitions, for a node in any state and a message with any fields:

- `step-tv` and `tick-tv` in [`Terms.antt`](raft/lemmas/Terms.antt): the term never falls, and if it stays the same, a
  node that had voted keeps its vote. So a node votes for one candidate at most in a term.
- `step-cl` and `tick-cl` in [`Logs.antt`](raft/lemmas/Logs.antt): the commit index never falls, and if it was at most
  the last index of the log, it still is. A new node starts with both at 0.
- `step-kp` and `tick-kp` in [`Leaders.antt`](raft/lemmas/Leaders.antt): a leader whose step leaves it in the same
  term keeps every entry of its log, at the same index with the same term, and its log does not get shorter. A tick
  leaves a leader's log as it is.
- `leader-commits` in [`Commits.antt`](raft/lemmas/Commits.antt): when `maybe_commit` moves a leader's commit index, the
  new index is past the old one, its entry is of the leader's term, and a majority of the voters have matched it.
- `follower-keeps`, in the same file: `maybe_append`, by which a follower takes a leader's entries, leaves the term of
  every index before the first conflicting entry as it was, and every index of the log if there is no conflict.

**A cluster has one leader at most in each term.** `one-leader` in [`Elections.antt`](raft/lemmas/Elections.antt)
proves it over the definitions for any number of nodes and any run of ticks and deliveries, on a network that loses,
repeats and reorders messages and lets in any message from outside but a granted vote. See below for what it assumes.

**The functions never panic, and always end.** Each is `#[total]`.

**Every program that Bazel builds here has no undefined behaviour, whatever comes in.** Those are the ones in
`example`, `tests/cluster_test` and `bench`. None reads or writes out of bounds, or uses freed or uninitialised memory.

- The proof covers a program with every crate below it, and with Rattle's standard library.
- It reaches down to the x86-64 executable.
- No crate here has `unsafe` code, calls foreign code, sets `proved = False`, lists modules as `unproved` or adds an
  axiom.

A program of yours that uses the library needs its own build, and gets its own proof.

## What the theorems assume

- **Numbers fit in 64 bits.** The theorems take the node's term, and the message's term and index, to be at most
  2 ^ 64 − 1, which every `u64` is. `deliver` in the example shows how a caller gets that bound.
- **A leader's log is not full.** `step-kp` takes a last index below 2 ^ 64 − 1, since indexes add with saturation.
- **One step at a time.** Each theorem is about one `step` or one `tick`. That they hold over a whole run follows by
  induction over its steps, and the example's `deliver` uses them that way, one message at a time.
- **For the cluster: a granted vote cannot be forged.** Any other message may come from outside with any fields.
- **For the cluster: no restarts.** A node never loses its state, so nothing is said of one that restarts from what
  it saved. Storage, applying entries and changes of the voters are not part of the model; the voters are the same
  list for every node, with at least one voter.
- **About `maybe_commit` and `maybe_append`.** `leader-commits` and `follower-keeps` are about the functions where a
  leader commits and a follower takes entries, not about `step` as a whole.

## What is not proved

| Question | What there is instead |
|:--|:--|
| Do the definitions say what the crate says? | They were written from its code, and 5,000 random scripts over clusters of 3 to 5 nodes agree with it in every step |
| Does a cluster keep log matching and leader completeness? | Nothing. Only election safety is proved of a cluster |
| Does a node that restarts from storage keep the promises? | Nothing. Restarts are not modelled |
| Does a cluster make progress? | Nothing |
| Is it fast? | [Benchmarks](README.md#benchmarks), and nothing is proved |
| Can a program run out of memory or stack? | Nothing. Either one ends the program, and the theorem allows that |

## What the proofs rest on

- **The definitions** in each `specs` folder.
- **The contracts.** A proof shows that the code does what they say, not that they say what you want.
- **AnTT**, which checks the proofs. It is new.
- **Rattle's front end**, which turns the source into the form that the proofs are about. It isn't proved correct, and
  is known to compile some programs wrongly. Such a program still gets its proof, but of something other than what the
  source says. The tests run a program that was proved, so they would show a wrong result.
- **The definitions**: what that form means, the logic, and the contracts of the standard library.
- **The machine model**: an x86-64-v3 processor and Linux, as Rattle describes them.
- **The build**: Rattle's own executable, Bazel and its caches.

## Known problems

- Rattle is a research preview. Its authors list known holes, such as stale proof caches, and expect more.
- The proofs were checked with commit `3237c1496` of Rattle only, and on one kind of machine.

## Check it yourself

The [quickstart](README.md#quickstart) has the steps. Trust Bazel's exit status: `bazel build //...` ends with 0 only
if every proof was accepted. If any axiom was used, Rattle prints it and lists it in `NAME.verdict.axioms`. There
should be none.
