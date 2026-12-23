// Copyright 2026 The raft-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// Replays the file named on the command line, which tests/oracle wrote with clusters of the crate's own nodes, through
// clusters of this library's nodes, and compares every answer, every message, every ready and the state of the node
// after each step. The first lines of tests/oracle/src/main.rs say how to read it. A case that the crate stopped is
// compared up to that step.

use log::{Entry, Error, HardState, MemStorage};
use raft::{Config, LightReady, Message, MessageType, RawNode, StateRole, new_message};

fn words(line: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut word: Vec<u8> = Vec::new();
    for &c in line {
        if c == b' ' {
            if !word.is_empty() {
                out.push(word);
                word = Vec::new();
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

fn num(w: &[u8]) -> u64 {
    let mut v: u64 = 0;
    for &c in w {
        v = v * 10 + (c - b'0') as u64;
    }
    v
}

fn nibble(c: u8) -> u8 {
    if c >= b'a' { c - b'a' + 10 } else { c - b'0' }
}

fn unhex(w: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if w == b"." {
        return out;
    }
    let mut i = 0;
    while i + 1 < w.len() {
        out.push(16 * nibble(w[i]) + nibble(w[i + 1]));
        i += 2;
    }
    out
}

fn hexed(b: &[u8]) -> String {
    if b.is_empty() {
        return ".".to_string();
    }
    let digits = b"0123456789abcdef";
    let mut out = String::new();
    for &x in b {
        out.push(digits[(x / 16) as usize] as char);
        out.push(digits[(x % 16) as usize] as char);
    }
    out
}

const TYPES: [(&[u8], MessageType); 12] = [
    (b"hup", MessageType::MsgHup),
    (b"beat", MessageType::MsgBeat),
    (b"propose", MessageType::MsgPropose),
    (b"append", MessageType::MsgAppend),
    (b"appendresp", MessageType::MsgAppendResponse),
    (b"vote", MessageType::MsgRequestVote),
    (b"voteresp", MessageType::MsgRequestVoteResponse),
    (b"heartbeat", MessageType::MsgHeartbeat),
    (b"heartbeatresp", MessageType::MsgHeartbeatResponse),
    (b"checkquorum", MessageType::MsgCheckQuorum),
    (b"prevote", MessageType::MsgRequestPreVote),
    (b"prevoteresp", MessageType::MsgRequestPreVoteResponse),
];

fn type_name(t: MessageType) -> String {
    for (name, u) in TYPES.iter() {
        if *u == t {
            return String::from_utf8_lossy(name).to_string();
        }
    }
    "other".to_string()
}

fn type_of(w: &[u8]) -> MessageType {
    for (name, u) in TYPES.iter() {
        if *name == w {
            return *u;
        }
    }
    MessageType::MsgHup
}

fn entries_text(es: &[Entry]) -> String {
    if es.is_empty() {
        return ".".to_string();
    }
    let mut out = String::new();
    for (k, e) in es.iter().enumerate() {
        if k > 0 {
            out.push(';');
        }
        out.push_str(&format!("{},{},{}", e.term, e.index, hexed(&e.data)));
    }
    out
}

fn entries_of(w: &[u8]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    if w == b"." {
        return out;
    }
    for item in w.split(|&c| c == b';') {
        let parts: Vec<&[u8]> = item.split(|&c| c == b',').collect();
        out.push(Entry { term: num(parts[0]), index: num(parts[1]), data: unhex(parts[2]), context: Vec::new() });
    }
    out
}

fn message_text(m: &Message) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {} {} {}",
        type_name(m.msg_type),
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

fn message_of(w: &[Vec<u8>]) -> Message {
    let mut m = new_message(num(&w[1]), type_of(&w[0]));
    m.from = num(&w[2]);
    m.term = num(&w[3]);
    m.log_term = num(&w[4]);
    m.index = num(&w[5]);
    m.commit = num(&w[6]);
    m.commit_term = num(&w[7]);
    m.reject = w[8] == b"1";
    m.reject_hint = num(&w[9]);
    m.entries = entries_of(&w[10]);
    m
}

fn copy(m: &Message) -> Message {
    raft::copy_message(m)
}

fn role_name(r: StateRole) -> &'static str {
    match r {
        StateRole::Follower => "follower",
        StateRole::Candidate => "candidate",
        StateRole::Leader => "leader",
        StateRole::PreCandidate => "precandidate",
    }
}

fn answer(r: Result<(), Error>) -> String {
    match r {
        Ok(()) => "ok".to_string(),
        Err(Error::StepLocalMsg) => "StepLocalMsg".to_string(),
        Err(Error::StepPeerNotFound) => "StepPeerNotFound".to_string(),
        Err(Error::ProposalDropped) => "ProposalDropped".to_string(),
        Err(_) => "other".to_string(),
    }
}

fn node_line(i: usize, n: &RawNode) -> String {
    let r = n.raft();
    let l = r.raft_log();
    format!(
        "n {} {} {} {} {} {} {} {} {}",
        i,
        r.term(),
        r.vote(),
        l.committed,
        l.applied,
        role_name(r.state()),
        r.leader_id(),
        l.last_index(),
        l.last_term()
    )
}

// Sorts by `to`, keeping the order of messages to one node.
fn sorted(ms: Vec<Message>) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    for m in ms {
        let mut k = out.len();
        while k > 0 && out[k - 1].to > m.to {
            k -= 1;
        }
        out.insert(k, m);
    }
    out
}

fn ready(out: &mut Vec<String>, net: &mut Vec<Message>, n: &mut RawNode, nodes: u64) -> bool {
    if !n.has_ready() {
        return false;
    }
    let mut rd = n.ready();
    let ss = match rd.ss() {
        Some(ss) => format!("{} {}", ss.leader_id, role_name(ss.raft_state)),
        None => "- -".to_string(),
    };
    let hs = match rd.hs() {
        Some(hs) => format!("{} {} {}", hs.term, hs.vote, hs.commit),
        None => "- - -".to_string(),
    };
    let mut sent = rd.take_messages();
    let committed = entries_text(rd.committed_entries());
    let entries = entries_text(rd.entries());
    let must_sync = rd.must_sync();
    if !rd.entries().is_empty() {
        let _ = n.mut_store().append(rd.entries());
    }
    if let Some(h) = rd.hs() {
        n.mut_store().set_hardstate(h);
    }
    for m in rd.take_persisted_messages() {
        sent.push(m);
    }
    let mut light: LightReady = n.advance(rd);
    let light_commit = match light.commit_index() {
        Some(c) => {
            let h = n.store().hard_state();
            n.mut_store().set_hardstate(HardState { term: h.term, vote: h.vote, commit: c });
            format!("{}", c)
        }
        None => "-".to_string(),
    };
    for m in light.take_messages() {
        sent.push(m);
    }
    let later = entries_text(light.committed_entries());
    n.advance_apply();
    out.push(format!("r {} {} {} {} {} {} {}", ss, hs, must_sync as u8, entries, committed, light_commit, later));
    for m in sorted(sent) {
        out.push(format!("p {}", message_text(&m)));
        if m.to >= 1 && m.to <= nodes {
            net.push(m);
        }
    }
    true
}

struct Cluster {
    nodes: Vec<RawNode>,
    net: Vec<Message>,
}

fn cluster(w: &[Vec<u8>]) -> Cluster {
    let n = num(&w[2]);
    let election = num(&w[3]) as usize;
    let mut voters: Vec<u64> = Vec::new();
    let mut id = 1;
    while id <= n {
        voters.push(id);
        id += 1;
    }
    let mut nodes: Vec<RawNode> = Vec::new();
    for &id in &voters {
        let mut c = Config::new(id);
        c.election_tick = election;
        c.heartbeat_tick = num(&w[4]) as usize;
        c.max_inflight_msgs = num(&w[5]) as usize;
        c.pre_vote = w[6] == b"1";
        c.check_quorum = w[7] == b"1";
        c.min_election_tick = election;
        c.max_election_tick = election + 1;
        match RawNode::new(&c, MemStorage::new_with_conf_state(voters.clone())) {
            Ok(r) => nodes.push(r),
            Err(_) => panic!("a node that the crate made"),
        }
    }
    Cluster { nodes, net: Vec::new() }
}

// Runs one step and gives the lines that the oracle writes after its `o` line.
fn step(c: &mut Cluster, w: &[Vec<u8>]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let op = &w[1];
    let n = c.nodes.len() as u64;
    let mut touched = if w.len() > 2 && op != b"deliver" && op != b"repeat" && op != b"lose" {
        Some(num(&w[2]) as usize - 1)
    } else {
        None
    };
    if op == b"tick" {
        let i = num(&w[2]) as usize - 1;
        let b = c.nodes[i].tick();
        out.push(format!("= {}", b as u8));
    } else if op == b"campaign" {
        let i = num(&w[2]) as usize - 1;
        out.push(format!("= {}", answer(c.nodes[i].campaign())));
    } else if op == b"propose" {
        let i = num(&w[2]) as usize - 1;
        out.push(format!("= {}", answer(c.nodes[i].propose(Vec::new(), unhex(&w[3])))));
    } else if op == b"lose" {
        c.net.remove(num(&w[2]) as usize);
        out.push("= ok".to_string());
    } else if op == b"deliver" || op == b"repeat" {
        let k = num(&w[2]) as usize;
        let m = if op == b"repeat" { copy(&c.net[k]) } else { c.net.remove(k) };
        let i = m.to as usize - 1;
        touched = Some(i);
        out.push(format!("= {}", answer(c.nodes[i].step(&m))));
    } else if op == b"inject" {
        let i = num(&w[2]) as usize - 1;
        let m = message_of(&w[3..]);
        out.push(format!("= {}", answer(c.nodes[i].step(&m))));
    } else if op == b"ready" {
        let i = num(&w[2]) as usize - 1;
        let mut r: Vec<String> = Vec::new();
        let b = ready(&mut r, &mut c.net, &mut c.nodes[i], n);
        out.push(format!("= {}", b as u8));
        for l in r {
            out.push(l);
        }
    }
    if let Some(i) = touched {
        out.push(node_line(i + 1, &c.nodes[i]));
    }
    out
}

fn main() {
    let path = std::env::args().nth(1).expect("a file of cases");
    let data = std::fs::read(path).expect("readable cases");
    let mut lines: Vec<&[u8]> = Vec::new();
    for line in data.split(|&c| c == b'\n') {
        if !line.is_empty() {
            lines.push(line);
        }
    }
    let mut cases = 0u64;
    let mut steps = 0u64;
    let mut failed = 0u64;
    let mut panicked = 0u64;
    let mut messages = 0u64;
    let mut readies = 0u64;
    let mut leaders = 0u64;
    let mut committed = 0u64;
    let mut skip = false;
    let mut c: Option<Cluster> = None;
    let mut i = 0;
    while i < lines.len() {
        let w = words(lines[i]);
        if w[0] == b"case" {
            cases += 1;
            skip = false;
            c = Some(cluster(&w));
            i += 1;
            continue;
        }
        if w[0] == b"panic" {
            panicked += 1;
            i += 1;
            continue;
        }
        let mut want: Vec<String> = Vec::new();
        let mut j = i + 1;
        while j < lines.len() && lines[j][0] != b'o' && lines[j][0] != b'c' && lines[j][0] != b'p' {
            want.push(String::from_utf8_lossy(lines[j]).to_string());
            j += 1;
        }
        while j < lines.len() && lines[j][0] == b'p' && lines[j].len() > 1 && lines[j][1] == b' ' {
            want.push(String::from_utf8_lossy(lines[j]).to_string());
            j += 1;
        }
        while j < lines.len() && lines[j][0] == b'n' {
            want.push(String::from_utf8_lossy(lines[j]).to_string());
            j += 1;
        }
        // A step that panicked in the crate ends its case.
        if j < lines.len() && lines[j][0] == b'p' && lines[j].starts_with(b"panic") {
            panicked += 1;
            i = j + 1;
            continue;
        }
        if !skip {
            steps += 1;
            let f = match &mut c {
                Some(f) => f,
                None => panic!("a step before a case"),
            };
            let got = step(f, &w);
            for l in &want {
                if l.starts_with("p ") {
                    messages += 1;
                }
                if l.starts_with("r ") {
                    readies += 1;
                }
                if l.starts_with("n ") && l.contains(" leader ") {
                    leaders += 1;
                }
            }
            if got != want {
                failed += 1;
                skip = true;
                println!("case {} step: {}", cases - 1, String::from_utf8_lossy(lines[i]));
                for l in &want {
                    println!("  wanted {}", l);
                }
                for l in &got {
                    println!("  got    {}", l);
                }
            }
            if let Some(f) = &c {
                for nd in &f.nodes {
                    if nd.raft().raft_log().committed > committed {
                        committed = nd.raft().raft_log().committed;
                    }
                }
            }
        }
        i = j;
    }
    println!("{} cases, {} steps, {} messages, {} readies, {} steps on a leader", cases, steps, messages, readies, leaders);
    println!("the highest commit index is {}", committed);
    if panicked > 0 {
        println!("{} cases stop early, where the crate stopped", panicked);
    }
    println!("{} steps passed, {} failed", steps - failed, failed);
}
