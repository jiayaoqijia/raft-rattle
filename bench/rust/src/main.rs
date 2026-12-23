// Copyright 2026 The raft-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// The benchmark of bench/src/main.rs, with raft 0.7.0.

use raft::eraftpb::{ConfState, Message, MessageType};
use raft::storage::MemStorage;
use raft::{Config, RawNode};
use std::hint::black_box;
use std::time::Instant;

const RUNS: usize = 10;
const ENTRIES: usize = 1000;

struct Node {
    raw: RawNode<MemStorage>,
    store: MemStorage,
}

fn cycle(n: &mut Node, net: &mut Vec<Message>) {
    if !n.raw.has_ready() {
        return;
    }
    let mut rd = n.raw.ready();
    let mut sent = rd.take_messages();
    if !rd.entries().is_empty() {
        n.store.wl().append(rd.entries()).unwrap();
    }
    if let Some(h) = rd.hs() {
        n.store.wl().set_hardstate(h.clone());
    }
    sent.extend(rd.take_persisted_messages());
    let mut light = n.raw.advance(rd);
    if let Some(c) = light.commit_index() {
        n.store.wl().mut_hard_state().set_commit(c);
    }
    sent.extend(light.take_messages());
    n.raw.advance_apply();
    net.extend(sent);
}

fn settle(nodes: &mut [Node], net: &mut Vec<Message>) {
    loop {
        for n in nodes.iter_mut() {
            cycle(n, net);
        }
        if net.is_empty() {
            return;
        }
        let batch: Vec<Message> = net.drain(..).collect();
        for m in batch {
            let to = m.to as usize - 1;
            let _ = nodes[to].raw.step(m);
        }
    }
}

fn cluster(logger: &slog::Logger) -> Vec<Node> {
    let voters: Vec<u64> = vec![1, 2, 3];
    let mut nodes = Vec::new();
    for id in 1..4 {
        let store = MemStorage::new_with_conf_state(ConfState::from((voters.clone(), vec![])));
        let config = Config { id, election_tick: 10, heartbeat_tick: 3, ..Default::default() };
        let raw = RawNode::new(&config, store.clone(), logger).unwrap();
        nodes.push(Node { raw, store });
    }
    nodes
}

fn report(name: &str, best: u64, calls: usize) {
    let tenths = best * 10 / calls as u64;
    println!("{:<40} {:>8}.{} ns", name, tenths / 10, tenths % 10);
}

fn main() {
    let logger = slog::Logger::root(slog::Discard, slog::o!());
    let mut best = [u64::MAX; 3];
    let mut sink = 0u64;
    let data = vec![7u8; 100];
    for _ in 0..RUNS {
        let start = Instant::now();
        let mut nodes = cluster(&logger);
        let mut net = Vec::new();
        let _ = nodes[0].raw.campaign();
        settle(&mut nodes, &mut net);
        best[0] = best[0].min(start.elapsed().as_nanos() as u64);
        sink = sink.wrapping_add(nodes[0].raw.raft.term);

        let start = Instant::now();
        for _ in 0..ENTRIES {
            let _ = nodes[0].raw.propose(Vec::new(), black_box(data.clone()));
            settle(&mut nodes, &mut net);
        }
        best[1] = best[1].min(start.elapsed().as_nanos() as u64);
        sink = sink.wrapping_add(nodes[2].raw.raft.raft_log.committed);

        let start = Instant::now();
        for _ in 0..ENTRIES {
            let mut m = Message::default();
            m.set_msg_type(MessageType::MsgHeartbeat);
            m.to = 2;
            m.from = 1;
            m.term = nodes[1].raw.raft.term;
            m.commit = nodes[1].raw.raft.raft_log.committed;
            let _ = nodes[1].raw.step(black_box(m));
            let mut rd = nodes[1].raw.ready();
            sink = sink.wrapping_add(rd.take_messages().len() as u64);
            let _ = nodes[1].raw.advance(rd);
        }
        best[2] = best[2].min(start.elapsed().as_nanos() as u64);
    }
    report("elect a leader of three", best[0], 1);
    report("commit an entry of 100 bytes in three", best[1], ENTRIES);
    report("a follower takes a heartbeat", best[2], ENTRIES);
    println!("({})", sink % 10);
}
