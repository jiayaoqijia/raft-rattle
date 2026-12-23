// Copyright 2026 The raft-rattle Authors
// SPDX-License-Identifier: GPL-3.0-only

// The benchmark: a cluster of three nodes in memory elects a leader, then commits entries one at a time, and a
// follower takes heartbeats. bench/rust does the same with the Rust crate.

use log::MemStorage;
use raft::{Config, Message, MessageType, RawNode, new_message};
use std::hint::black_box;
use std::time::Instant;

const RUNS: usize = 10;
const ENTRIES: usize = 1000;

fn cycle(n: &mut RawNode, net: &mut Vec<Message>) {
    if !n.has_ready() {
        return;
    }
    let mut rd = n.ready();
    let mut sent = rd.take_messages();
    if !rd.entries().is_empty() {
        let _ = n.mut_store().append(rd.entries());
    }
    if let Some(h) = rd.hs() {
        n.mut_store().set_hardstate(h);
    }
    for m in rd.take_persisted_messages() {
        sent.push(m);
    }
    let mut light = n.advance(rd);
    for m in light.take_messages() {
        sent.push(m);
    }
    n.advance_apply();
    for m in sent {
        net.push(m);
    }
}

fn settle(nodes: &mut Vec<RawNode>, net: &mut Vec<Message>) {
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
            let _ = nodes[to].step(&m);
        }
    }
}

fn cluster() -> Vec<RawNode> {
    let voters = vec![1, 2, 3];
    let mut nodes = Vec::new();
    for id in 1..4 {
        let mut c = Config::new(id);
        c.election_tick = 10;
        c.heartbeat_tick = 3;
        nodes.push(RawNode::new(&c, MemStorage::new_with_conf_state(voters.clone())).unwrap());
    }
    nodes
}

fn report(name: &str, best: u64, calls: usize) {
    let tenths = best * 10 / calls as u64;
    println!("{:<40} {:>8}.{} ns", name, tenths / 10, tenths % 10);
}

fn main() {
    let mut best = [u64::MAX; 3];
    let mut sink = 0u64;
    let data = vec![7u8; 100];
    for _ in 0..RUNS {
        let start = Instant::now();
        let mut nodes = cluster();
        let mut net = Vec::new();
        let _ = nodes[0].campaign();
        settle(&mut nodes, &mut net);
        best[0] = best[0].min(start.elapsed().as_nanos() as u64);
        sink = sink.wrapping_add(nodes[0].raft().term());

        let start = Instant::now();
        for _ in 0..ENTRIES {
            let _ = nodes[0].propose(Vec::new(), black_box(data.clone()));
            settle(&mut nodes, &mut net);
        }
        best[1] = best[1].min(start.elapsed().as_nanos() as u64);
        sink = sink.wrapping_add(nodes[2].raft().raft_log().committed);

        let start = Instant::now();
        for _ in 0..ENTRIES {
            let mut m = new_message(2, MessageType::MsgHeartbeat);
            m.from = 1;
            m.term = nodes[1].raft().term();
            m.commit = nodes[1].raft().raft_log().committed;
            let _ = nodes[1].step(black_box(&m));
            let mut rd = nodes[1].ready();
            sink = sink.wrapping_add(rd.take_messages().len() as u64);
            let _ = nodes[1].advance(rd);
        }
        best[2] = best[2].min(start.elapsed().as_nanos() as u64);
    }
    report("elect a leader of three", best[0], 1);
    report("commit an entry of 100 bytes in three", best[1], ENTRIES);
    report("a follower takes a heartbeat", best[2], ENTRIES);
    println!("({})", sink % 10);
}
