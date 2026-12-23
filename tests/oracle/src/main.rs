// Copyright 2026 The raft-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

//! Runs random scripts through clusters of 3 to 5 `RawNode`s of raft 0.7.0 over `MemStorage`, with a network that
//! loses, repeats and reorders messages, and writes each step with the crate's answers, for tests/cluster_test to
//! replay. `oracle CASES` writes to standard output. The lines of a case:
//!
//! ```text
//! case N NODES ELECTION HEARTBEAT INFLIGHT PREVOTE CHECKQUORUM
//! o OP ARGS...          a step:
//!                         tick I, campaign I, propose I HEX, deliver K, repeat K, lose K,
//!                         inject I MESSAGE (a message that no node of the cluster wrote), ready I
//! = ANSWER              its answer: ok, an error's name, or for tick and ready, 0 or 1
//! p MESSAGE             each message that the step sent, in the order of their `to`, stably
//! r FIELDS              for ready: what the Ready held (see `ready`)
//! n I TERM VOTE COMMIT APPLIED ROLE LEADER LAST LASTTERM
//!                       the node of the step after it
//! panic WHY             the crate panicked: the case ends there
//! ```
//!
//! A message is `TYPE TO FROM TERM LOGTERM INDEX COMMIT COMMITTERM REJECT HINT ENTRIES`, where ENTRIES is `.` or
//! `TERM,INDEX,HEX` items joined by `;`, and HEX is `.` for no bytes. `deliver K` takes the message at place K of the
//! network out and gives it to its node; `repeat K` gives it and leaves it there; `lose K` takes it out. Messages sent
//! join the network at its end.

use raft::eraftpb::{ConfState, Entry, Message, MessageType};
use raft::storage::MemStorage;
use raft::{Config, RawNode, StateRole, NO_LIMIT};
use std::fmt::Write as _;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};

struct Random(u64);

impl Random {
    // SplitMix64, by Sebastiano Vigna, in the public domain.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return ".".to_string();
    }
    let mut s = String::new();
    for x in b {
        write!(s, "{x:02x}").unwrap();
    }
    s
}

const TYPES: [MessageType; 12] = [
    MessageType::MsgHup,
    MessageType::MsgBeat,
    MessageType::MsgPropose,
    MessageType::MsgAppend,
    MessageType::MsgAppendResponse,
    MessageType::MsgRequestVote,
    MessageType::MsgRequestVoteResponse,
    MessageType::MsgHeartbeat,
    MessageType::MsgHeartbeatResponse,
    MessageType::MsgCheckQuorum,
    MessageType::MsgRequestPreVote,
    MessageType::MsgRequestPreVoteResponse,
];

fn type_name(t: MessageType) -> &'static str {
    match t {
        MessageType::MsgHup => "hup",
        MessageType::MsgBeat => "beat",
        MessageType::MsgPropose => "propose",
        MessageType::MsgAppend => "append",
        MessageType::MsgAppendResponse => "appendresp",
        MessageType::MsgRequestVote => "vote",
        MessageType::MsgRequestVoteResponse => "voteresp",
        MessageType::MsgHeartbeat => "heartbeat",
        MessageType::MsgHeartbeatResponse => "heartbeatresp",
        MessageType::MsgCheckQuorum => "checkquorum",
        MessageType::MsgRequestPreVote => "prevote",
        MessageType::MsgRequestPreVoteResponse => "prevoteresp",
        _ => "other",
    }
}

fn entries_text(es: &[Entry]) -> String {
    if es.is_empty() {
        return ".".to_string();
    }
    let parts: Vec<String> = es.iter().map(|e| format!("{},{},{}", e.term, e.index, hex(&e.data))).collect();
    parts.join(";")
}

fn message_text(m: &Message) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {} {} {}",
        type_name(m.get_msg_type()),
        m.to,
        m.from,
        m.term,
        m.log_term,
        m.index,
        m.commit,
        m.commit_term,
        m.reject as u8,
        m.reject_hint,
        entries_text(&m.entries)
    )
}

fn role_name(r: StateRole) -> &'static str {
    match r {
        StateRole::Follower => "follower",
        StateRole::Candidate => "candidate",
        StateRole::Leader => "leader",
        StateRole::PreCandidate => "precandidate",
    }
}

fn error_name(e: &raft::Error) -> &'static str {
    match e {
        raft::Error::StepLocalMsg => "StepLocalMsg",
        raft::Error::StepPeerNotFound => "StepPeerNotFound",
        raft::Error::ProposalDropped => "ProposalDropped",
        _ => "other",
    }
}

fn answer(r: raft::Result<()>) -> String {
    match r {
        Ok(()) => "ok".to_string(),
        Err(e) => error_name(&e).to_string(),
    }
}

struct Node {
    raw: RawNode<MemStorage>,
    store: MemStorage,
}

fn node_line(i: usize, n: &Node) -> String {
    let r = &n.raw.raft;
    format!(
        "n {} {} {} {} {} {} {} {} {}",
        i,
        r.term,
        r.vote,
        r.raft_log.committed,
        r.raft_log.applied,
        role_name(r.state),
        r.leader_id,
        r.raft_log.last_index(),
        r.raft_log.last_term()
    )
}

fn sorted(mut ms: Vec<Message>) -> Vec<Message> {
    ms.sort_by_key(|m| m.to);
    ms
}

fn random_message(rng: &mut Random, nodes: u64, to: u64, lasts: &[u64]) -> Message {
    let last = lasts[to as usize - 1];
    let mut m = Message::default();
    m.set_msg_type(TYPES[rng.below(12) as usize]);
    m.to = to;
    m.from = 1 + rng.below(nodes + 1);
    m.term = rng.below(6);
    // A message without a term goes only from a node to itself, or is a pre-vote answer; a proposal has none.
    let local = matches!(m.get_msg_type(), MessageType::MsgHup | MessageType::MsgBeat | MessageType::MsgCheckQuorum);
    let free = matches!(m.get_msg_type(), MessageType::MsgRequestPreVoteResponse);
    if m.get_msg_type() == MessageType::MsgPropose {
        m.term = 0;
    } else if m.term == 0 && !local && !free {
        m.term = 1 + rng.below(5);
    }
    m.log_term = rng.below(6);
    m.index = rng.below(8);
    // A leader's append past index 0 names a term.
    if m.get_msg_type() == MessageType::MsgAppend && m.index > 0 && m.log_term == 0 {
        m.log_term = 1 + rng.below(5);
    }
    m.commit = rng.below(8);
    // Within the receiver's log, as a node of the cluster writes them, and an answer within its sender's.
    m.commit = m.commit.min(last);
    m.index = m.index.min(last);
    if matches!(m.get_msg_type(), MessageType::MsgAppendResponse | MessageType::MsgHeartbeatResponse) {
        let from_last = if m.from <= nodes { lasts[m.from as usize - 1] } else { 0 };
        m.index = m.index.min(from_last);
        m.commit = m.commit.min(from_last);
    }
    m.commit_term = rng.below(6);
    m.reject = rng.chance(30);
    m.reject_hint = rng.below(8);
    // A proposal has one entry or more.
    let n = if m.get_msg_type() == MessageType::MsgPropose { 1 + rng.below(2) } else { rng.below(3) };
    for k in 0..n {
        let mut e = Entry::default();
        e.term = 1 + rng.below(5);
        e.index = m.index + 1 + k;
        e.data = vec![rng.below(256) as u8].into();
        m.entries.push(e);
    }
    m
}

// What one ready of node `i` holds, and what its advance gives; the messages go to the network.
fn ready(out: &mut String, net: &mut Vec<Message>, n: &mut Node, nodes: u64) -> bool {
    if !n.raw.has_ready() {
        return false;
    }
    let mut rd = n.raw.ready();
    let ss = match rd.ss() {
        Some(ss) => format!("{} {}", ss.leader_id, role_name(ss.raft_state)),
        None => "- -".to_string(),
    };
    let hs = match rd.hs() {
        Some(hs) => format!("{} {} {}", hs.term, hs.vote, hs.commit),
        None => "- - -".to_string(),
    };
    let mut sent = rd.take_messages();
    let committed = rd.take_committed_entries();
    let entries = rd.entries().clone();
    let must_sync = rd.must_sync();
    if !entries.is_empty() {
        n.store.wl().append(&entries).unwrap();
    }
    if let Some(h) = rd.hs() {
        n.store.wl().set_hardstate(h.clone());
    }
    sent.extend(rd.take_persisted_messages());
    let mut light = n.raw.advance(rd);
    let light_commit = match light.commit_index() {
        Some(c) => {
            n.store.wl().mut_hard_state().set_commit(c);
            c.to_string()
        }
        None => "-".to_string(),
    };
    sent.extend(light.take_messages());
    let later = light.take_committed_entries();
    n.raw.advance_apply();
    writeln!(
        out,
        "r {} {} {} {} {} {} {}",
        ss,
        hs,
        must_sync as u8,
        entries_text(&entries),
        entries_text(&committed),
        light_commit,
        entries_text(&later)
    )
    .unwrap();
    for m in sorted(sent) {
        writeln!(out, "p {}", message_text(&m)).unwrap();
        // A message to a node outside the cluster is lost.
        if m.to >= 1 && m.to <= nodes {
            net.push(m);
        }
    }
    true
}

fn run_case(case: u64, rng: &mut Random, out: &mut String) {
    let nodes = 3 + rng.below(3);
    let election = 4 + rng.below(8) as usize;
    let heartbeat = 1 + rng.below(election as u64 - 1) as usize;
    let inflight = 1 + rng.below(4) as usize;
    let pre_vote = rng.chance(50);
    let check_quorum = rng.chance(50);
    // Half the cases see messages that no node of the cluster wrote.
    let forge = rng.chance(50);
    writeln!(out, "case {case} {nodes} {election} {heartbeat} {inflight} {} {}", pre_vote as u8, check_quorum as u8)
        .unwrap();
    let logger = slog::Logger::root(slog::Discard, slog::o!());
    let voters: Vec<u64> = (1..=nodes).collect();
    let mut cluster: Vec<Node> = Vec::new();
    for id in 1..=nodes {
        let store = MemStorage::new_with_conf_state(ConfState::from((voters.clone(), vec![])));
        let config = Config {
            id,
            election_tick: election,
            heartbeat_tick: heartbeat,
            max_inflight_msgs: inflight,
            pre_vote,
            check_quorum,
            max_size_per_msg: NO_LIMIT,
            min_election_tick: election,
            max_election_tick: election + 1,
            ..Default::default()
        };
        let raw = RawNode::new(&config, store.clone(), &logger).unwrap();
        cluster.push(Node { raw, store });
    }
    let mut net: Vec<Message> = Vec::new();
    let steps = 100 + rng.below(700);
    for _ in 0..steps {
        let i = rng.below(nodes) as usize;
        let roll = rng.below(100);
        let mut t = String::new();
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut touched = i;
            if roll < 30 {
                writeln!(t, "o tick {}", i + 1).unwrap();
                let b = cluster[i].raw.tick();
                writeln!(t, "= {}", b as u8).unwrap();
            } else if roll < 33 {
                writeln!(t, "o campaign {}", i + 1).unwrap();
                let a = answer(cluster[i].raw.campaign());
                writeln!(t, "= {a}").unwrap();
            } else if roll < 40 {
                let len = rng.below(4) as usize;
                let data: Vec<u8> = (0..len).map(|_| rng.below(256) as u8).collect();
                writeln!(t, "o propose {} {}", i + 1, hex(&data)).unwrap();
                let a = answer(cluster[i].raw.propose(vec![], data));
                writeln!(t, "= {a}").unwrap();
            } else if roll < 70 && !net.is_empty() {
                let k = rng.below(net.len() as u64) as usize;
                let pick = rng.below(100);
                if pick < 10 {
                    writeln!(t, "o lose {k}").unwrap();
                    net.remove(k);
                    writeln!(t, "= ok").unwrap();
                    return None;
                }
                let m = if pick < 20 {
                    writeln!(t, "o repeat {k}").unwrap();
                    net[k].clone()
                } else {
                    writeln!(t, "o deliver {k}").unwrap();
                    net.remove(k)
                };
                touched = m.to as usize - 1;
                let a = answer(cluster[touched].raw.step(m));
                writeln!(t, "= {a}").unwrap();
            } else if roll < 71 && forge {
                let lasts: Vec<u64> = cluster.iter().map(|n| n.raw.raft.raft_log.last_index()).collect();
                let m = random_message(rng, nodes, i as u64 + 1, &lasts);
                writeln!(t, "o inject {} {}", i + 1, message_text(&m)).unwrap();
                let a = answer(cluster[i].raw.step(m));
                writeln!(t, "= {a}").unwrap();
            } else {
                writeln!(t, "o ready {}", i + 1).unwrap();
                let mut r = String::new();
                let b = ready(&mut r, &mut net, &mut cluster[i], nodes);
                writeln!(t, "= {}", b as u8).unwrap();
                t.push_str(&r);
            }
            Some(touched)
        }));
        out.push_str(&t);
        match result {
            Ok(touched) => {
                if let Some(j) = touched {
                    writeln!(out, "{}", node_line(j + 1, &cluster[j])).unwrap();
                }
            }
            Err(e) => {
                let why = match e.downcast_ref::<String>() {
                    Some(w) => w.clone(),
                    None => e.downcast_ref::<&str>().map(|w| w.to_string()).unwrap_or_default(),
                };
                writeln!(out, "panic {}", why.replace('\n', " ")).unwrap();
                return;
            }
        }
    }
}

fn main() {
    let cases: u64 = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(1000);
    std::panic::set_hook(Box::new(|_| {}));
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let mut rng = Random(0x5241_4654);
    for case in 0..cases {
        let mut out = String::new();
        run_case(case, &mut rng, &mut out);
        lock.write_all(out.as_bytes()).unwrap();
    }
}
