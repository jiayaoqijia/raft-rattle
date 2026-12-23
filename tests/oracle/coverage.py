# Copyright 2026 The raft-rattle Authors
# SPDX-License-Identifier: GPL-3.0-only
# coverage.py CASES: counts what the scripts that tests/oracle wrote reach.
import sys
from collections import Counter

c = Counter()
roles = {}
top_term = 0
top_commit = 0
for line in open(sys.argv[1]):
    w = line.split()
    if not w:
        continue
    if w[0] == 'case':
        roles = {}
        c['cases'] += 1
    elif w[0] == 'p':
        t = w[1]
        c['message ' + t] += 1
        if t == 'appendresp' and w[9] == '1':
            c['rejected appends'] += 1
        if t in ('voteresp', 'prevoteresp'):
            c[('rejected ' if w[9] == '1' else 'granted ') + t] += 1
    elif w[0] == 'n':
        i, term, role = w[1], int(w[2]), w[6]
        top_term = max(top_term, term)
        top_commit = max(top_commit, int(w[4]))
        old = roles.get(i)
        if old != role:
            c[f'{old} to {role}'] += 1
        roles[i] = role
    elif w[0] == 'o':
        c['step ' + w[1]] += 1
for k in sorted(c):
    print(f'{c[k]:>9}  {k}')
print(f'{top_term:>9}  highest term')
print(f'{top_commit:>9}  highest commit index')
