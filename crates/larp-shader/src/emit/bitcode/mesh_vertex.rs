/*shapes{*/
//! Splits a translated mesh shader (`ms_6_6`, 32 threads × 4 rounds or 128 threads; 128 vertices
//! and 128 triangles) directly on [`super::Module`] into:
//! - a vertex shader (`vs_6_6`, `SV_VertexID = group * 128 + corner`)
//! - a compute shader (`cs_6_6`, 128 threads/group) that writes the triangle corner indices into
//!   the ring buffer (`space 7`: `b1` slot, `t0` draw args, `u0` index ring).
//!
//! (The same file is in Native's converter, `native/darner/crates/darner-shader`; this one differs where it says Shiraz.)
//!
//! Ported from SlopFactory's `mesh2vertex.py` (GPL-3.0-or-later) to operate natively on Darner's
//! SSA [`Module`] without external tools, plus support for Darner's `space 1` root descriptors
//! (`t2`, `t3`, `t128`, `b128`).

use std::collections::{BTreeSet, HashMap, HashSet};

use super::super::container::SigElement;
use super::super::shader::{ExtraBinding, ExtraKind, PROMOTED_TABLE_SRV_SPACE as TABLE_SPACE, ROOT_CBV_SPACE, Shader, USER_DATA_SPACE, flags};
use super::{Attr, Bin, Const, Inst, Module, Op, Term, Ty, V, for_each_operand, pred, successors};

const SEVERAL: &str = "the same for the whole group only with one piece a group";

/// What a mesh program came apart into.
pub(crate) struct Pair {
    pub vertex: Vec<u8>,
    pub corners: Vec<u8>,
    /// What the corners' program reads: register, space, class (0 a resource, 2 constants).
    pub reads: Vec<(u32, u32, u8)>,
}

/// Splits a finished, pre-metadata mesh [`Shader`], or returns a refusal reason.
pub(crate) fn split_with_reason(shader: &Shader) -> Result<Pair, &'static str> {
    let wide = refusals(shader)?;
    match (build_vertex(shader, wide, false), build_corners(shader, wide, false)) {
        (Ok(vertex), Ok((corners, reads))) => Ok(Pair { vertex, corners, reads }),
        (Err(e1), _) | (_, Err(e1)) if e1 == SEVERAL => {
            let vertex = build_vertex(shader, wide, true)?;
            let (corners, reads) = build_corners(shader, wide, true)?;
            Ok(Pair { vertex, corners, reads })
        }
        (Err(e), _) => Err(e),
        (_, Err(e)) => Err(e),
    }
}

fn call_name(m: &Module, inst: u32) -> Option<&str> {
    let Op::Call(fid, _) = m.insts[inst as usize].op else { return None };
    Some(m.funcs[fid as usize].name.as_str())
}

fn dx_op_name(m: &Module, inst: u32) -> Option<&str> {
    call_name(m, inst)?.strip_prefix("dx.op.")
}

fn res_bind_of(m: &Module, v: V) -> Option<(u32, u32, u8)> {
    let V::Const(cid) = v else { return None };
    match &m.consts[cid as usize].1 {
        Const::Aggregate(fields) if fields.len() == 4 => {
            let reg = m.int_value(V::Const(fields[0]))? as u32;
            let space = m.int_value(V::Const(fields[2]))? as u32;
            let class = m.int_value(V::Const(fields[3]))? as u8;
            Some((reg, space, class))
        }
        _ => None,
    }
}

fn refusals(s: &Shader) -> Result<bool, &'static str> {
    if s.mesh.is_none() {
        return Err("not a mesh program");
    }
    let wide = match s.threads {
        Some([32, 1, 1]) => false,
        Some([128, 1, 1]) => true,
        _ => return Err("not 32 or 128 threads"),
    };
    if s.lds_dwords != 0 || s.lds.is_some() || s.m.globals.iter().any(|g| g.space == 3) {
        return Err("the group shares memory");
    }
    let reached = s.m.reached();
    let mut mesh_counts = 0usize;
    for (b, blk) in s.m.blocks.iter().enumerate() {
        if !reached[b] {
            continue;
        }
        for &i in &blk.phis {
            if s.m.insts[i as usize].ty == s.t.handle {
                return Err("a handle chosen by a phi or select");
            }
        }
        for &i in &blk.body {
            let inst = &s.m.insts[i as usize];
            match &inst.op {
                Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => return Err("memory is written"),
                Op::Select(..) if inst.ty == s.t.handle => return Err("a handle chosen by a phi or select"),
                Op::Call(fid, args) => {
                    let full = s.m.funcs[*fid as usize].name.as_str();
                    let Some(op) = full.strip_prefix("dx.op.") else { continue };
                    if op.starts_with("storePrimitiveOutput") {
                        return Err("something for a triangle");
                    }
                    if op.starts_with("getMeshPayload") {
                        return Err("a payload from an amplification program");
                    }
                    if op == "barrier" {
                        return Err("a barrier");
                    }
                    if op.starts_with("bufferStore")
                        || op.starts_with("textureStore")
                        || op.starts_with("rawBufferStore")
                        || op.starts_with("atomic")
                        || op == "bufferUpdateCounter"
                        || op.starts_with("writeSamplerFeedback")
                    {
                        return Err("memory is written");
                    }
                    if op == "setMeshOutputCounts" {
                        mesh_counts += 1;
                        if args.len() < 3
                            || !(1..3).all(|n| s.m.int_value(args[n]).is_some_and(|count| (0..=128).contains(&count)))
                        {
                            // (Shiraz: fewer do as well, `meshexact`. What such a program writes past its own count the console never showed.)
                            return Err("its counts are not known");
                        }
                    }
                    if op == "createHandleFromBinding" && args.get(2).and_then(|&v| s.m.int_value(v)).is_none() {
                        return Err("a binding chosen by a value");
                    }
                }
                _ => {}
            }
        }
    }
    if mesh_counts != 1 {
        return Err("its counts are not said once");
    }
    Ok(wide)
}

// ---- CFG, dominators, post-dominators -----------------------------------------------------------

struct Cfg {
    n: usize,
    succ: Vec<Vec<usize>>,
    pred: Vec<Vec<usize>>,
    rpo: Vec<usize>,
    rpo_num: Vec<usize>,
    idom: Vec<usize>,
    pdom: Vec<usize>,
    cond: Vec<Option<u32>>,
}

impl Cfg {
    fn build(m: &Module) -> Self {
        let n = m.blocks.len();
        let mut succ = vec![Vec::new(); n];
        let mut cond = vec![None; n];
        for (b, blk) in m.blocks.iter().enumerate() {
            let s = successors(blk.term);
            let mut v = Vec::new();
            for &x in s.iter() {
                if !v.contains(&x) {
                    v.push(x);
                }
            }
            succ[b] = v;
            if let Some(Term::CondBr(V::Inst(c), t, f)) = blk.term
                && t != f
            {
                cond[b] = Some(c);
            }
        }
        let (rpo, rpo_num, pred, idom) = doms(0, n, &succ);
        // Post-dominators on the reversed CFG with virtual exit node `n`.
        let exit = n;
        let mut rev_succ = vec![Vec::new(); n + 1];
        for &b in &rpo {
            if succ[b].is_empty() {
                rev_succ[exit].push(b);
            } else {
                for &s in &succ[b] {
                    if rpo_num[s] != usize::MAX {
                        rev_succ[s].push(b);
                    }
                }
            }
        }
        let (_, _, _, pdom) = doms(exit, n + 1, &rev_succ);
        Cfg { n, succ, pred, rpo, rpo_num, idom, pdom, cond }
    }

    fn dm(&self, x: usize, mut y: usize) -> bool {
        if self.rpo_num[x] == usize::MAX || self.rpo_num[y] == usize::MAX {
            return false;
        }
        while self.rpo_num[y] > self.rpo_num[x] {
            let d = self.idom[y];
            if d == y || d == usize::MAX {
                return false;
            }
            y = d;
        }
        x == y
    }
}

fn doms(first: usize, n: usize, succ: &[Vec<usize>]) -> (Vec<usize>, Vec<usize>, Vec<Vec<usize>>, Vec<usize>) {
    let mut seen = vec![false; n];
    let mut order = Vec::new();
    let mut stack = vec![(first, 0usize)];
    seen[first] = true;
    while let Some(top) = stack.last_mut() {
        let (b, k) = *top;
        if k < succ[b].len() {
            let s = succ[b][k];
            top.1 += 1;
            if !seen[s] {
                seen[s] = true;
                stack.push((s, 0));
            }
        } else {
            order.push(b);
            stack.pop();
        }
    }
    order.reverse();
    let mut num = vec![usize::MAX; n];
    for (i, &b) in order.iter().enumerate() {
        num[b] = i;
    }
    let mut pred = vec![Vec::new(); n];
    for &b in &order {
        for &s in &succ[b] {
            if num[s] != usize::MAX {
                pred[s].push(b);
            }
        }
    }
    let mut idom = vec![usize::MAX; n];
    idom[first] = first;
    let mut changed = true;
    while changed {
        changed = false;
        for &b in &order[1..] {
            let mut it = pred[b].iter().copied().filter(|&p| idom[p] != usize::MAX);
            let Some(mut d) = it.next() else { continue };
            for mut p in it {
                while d != p {
                    while num[d] > num[p] {
                        d = idom[d];
                    }
                    while num[p] > num[d] {
                        p = idom[p];
                    }
                }
            }
            if idom[b] != d {
                idom[b] = d;
                changed = true;
            }
        }
    }
    (order, num, pred, idom)
}

// ---- Module rewriting helpers -------------------------------------------------------------------

fn sub_v(slot: &mut V, old: V, new: V) {
    if *slot == old {
        *slot = new;
    }
}

fn sub(m: &mut Module, old: V, new: V) {
    if old == new {
        return;
    }
    for inst in &mut m.insts {
        match &mut inst.op {
            Op::Bin(_, a, b) | Op::Cmp(_, a, b) | Op::Store(a, b) | Op::AtomicRmw(_, a, b) => {
                sub_v(a, old, new);
                sub_v(b, old, new);
            }
            Op::Cast(_, a) | Op::Extract(a, _) | Op::Load(a) => sub_v(a, old, new),
            Op::Select(a, b, c) | Op::CmpXchg(a, b, c) => {
                sub_v(a, old, new);
                sub_v(b, old, new);
                sub_v(c, old, new);
            }
            Op::Call(_, args) => args.iter_mut().for_each(|a| sub_v(a, old, new)),
            Op::Phi(inc) => inc.iter_mut().for_each(|(v, _)| sub_v(v, old, new)),
            Op::Gep(_, base, idx) => {
                sub_v(base, old, new);
                idx.iter_mut().for_each(|a| sub_v(a, old, new));
            }
        }
    }
    for blk in &mut m.blocks {
        if let Some(Term::CondBr(c, _, _)) = &mut blk.term {
            sub_v(c, old, new);
        }
    }
}

fn has_side_effect(m: &Module, inst: u32) -> bool {
    match &m.insts[inst as usize].op {
        Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => true,
        Op::Call(fid, _) => {
            let full = m.funcs[*fid as usize].name.as_str();
            let Some(op) = full.strip_prefix("dx.op.") else { return true };
            op.starts_with("storeOutput")
                || op.starts_with("storeVertexOutput")
                || op.starts_with("storePrimitiveOutput")
                || op.starts_with("emitIndices")
                || op == "setMeshOutputCounts"
                || op.starts_with("rawBufferStore")
                || op.starts_with("bufferStore")
                || op.starts_with("textureStore")
                || op.starts_with("atomic")
                || op == "barrier"
                || op == "discard"
                || op == "bufferUpdateCounter"
                || op.starts_with("writeSamplerFeedback")
        }
        _ => false,
    }
}

fn prune(m: &mut Module) {
    let reached = m.reached();
    let mut preds = vec![Vec::new(); m.blocks.len()];
    for (b, blk) in m.blocks.iter().enumerate() {
        if !reached[b] {
            continue;
        }
        for &s in successors(blk.term).iter() {
            if reached[s] && !preds[s].contains(&b) {
                preds[s].push(b);
            }
        }
    }
    for b in 0..m.blocks.len() {
        if !reached[b] {
            m.blocks[b].phis.clear();
            m.blocks[b].body.clear();
            m.blocks[b].term = None;
            continue;
        }
        let phis = m.blocks[b].phis.clone();
        for p in phis {
            if let Op::Phi(inc) = &mut m.insts[p as usize].op {
                inc.retain(|&(_, pb)| preds[b].contains(&pb));
            }
        }
    }
    // Iteratively drop unused pure instructions (phis and body).
    loop {
        let mut used = vec![false; m.insts.len()];
        for (b, blk) in m.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &i in blk.phis.iter().chain(&blk.body) {
                for_each_operand(&m.insts[i as usize].op, |v| {
                    if let V::Inst(id) = v {
                        used[id as usize] = true;
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(c), _, _)) = blk.term {
                used[c as usize] = true;
            }
        }
        let mut removed = false;
        for b in 0..m.blocks.len() {
            if !reached[b] {
                continue;
            }
            let before = m.blocks[b].phis.len() + m.blocks[b].body.len();
            m.blocks[b].phis.retain(|&i| used[i as usize]);
            let keep: Vec<u32> = m.blocks[b]
                .body
                .iter()
                .copied()
                .filter(|&i| used[i as usize] || has_side_effect(m, i))
                .collect();
            m.blocks[b].body = keep;
            if m.blocks[b].phis.len() + m.blocks[b].body.len() != before {
                removed = true;
            }
        }
        if !removed {
            break;
        }
    }
}

fn push_inst_at(m: &mut Module, block: usize, at: usize, ty: Ty, op: Op) -> V {
    let id = m.insts.len() as u32;
    m.insts.push(Inst { ty, op });
    m.blocks[block].body.insert(at, id);
    V::Inst(id)
}

fn push_inst_end(m: &mut Module, block: usize, ty: Ty, op: Op) -> V {
    let id = m.insts.len() as u32;
    m.insts.push(Inst { ty, op });
    m.blocks[block].body.push(id);
    V::Inst(id)
}

fn declare_dx_op(m: &mut Module, name: &str, attr: Attr, ret: Ty, args: &[V]) -> V {
    let i32t = m.int(32);
    if let Some(f) = m.existing_dx_op(name, ret, i32t, args) {
        return f;
    }
    let mut params = Vec::with_capacity(1 + args.len());
    params.push(i32t);
    params.extend(args.iter().map(|&a| m.type_of(a)));
    let fty = m.func_ty(ret, params);
    m.ptr(fty);
    m.function(&format!("dx.op.{name}"), fty, Some(attr), false)
}

fn call_dx_op_at(m: &mut Module, block: usize, at: usize, name: &str, attr: Attr, ret: Ty, opcode: u32, args: &[V]) -> V {
    let f = declare_dx_op(m, name, attr, ret, args);
    let V::Func(fid) = f else { unreachable!() };
    let mut all = Vec::with_capacity(1 + args.len());
    all.push(m.i32(opcode));
    all.extend_from_slice(args);
    push_inst_at(m, block, at, ret, Op::Call(fid, all))
}

fn call_dx_op_end(m: &mut Module, block: usize, name: &str, attr: Attr, ret: Ty, opcode: u32, args: &[V]) -> V {
    let f = declare_dx_op(m, name, attr, ret, args);
    let V::Func(fid) = f else { unreachable!() };
    let mut all = Vec::with_capacity(1 + args.len());
    all.push(m.i32(opcode));
    all.extend_from_slice(args);
    push_inst_end(m, block, ret, Op::Call(fid, all))
}

fn drop_ops(m: &mut Module, pred_name: impl Fn(&str) -> bool) {
    for b in 0..m.blocks.len() {
        let mut keep = Vec::with_capacity(m.blocks[b].body.len());
        for &i in &m.blocks[b].body {
            let drop_it = dx_op_name(m, i).is_some_and(&pred_name);
            if !drop_it {
                keep.push(i);
            }
        }
        m.blocks[b].body = keep;
    }
}

// ---- Core transformations (matching mesh2vertex.py) ---------------------------------------------

fn unround(m: &mut Module, wide: bool, local: V, skip_inst: Option<u32>) -> Result<HashSet<u32>, &'static str> {
    let i32t = m.int(32);
    let c0 = m.i32(0);
    let c5 = m.i32(5);
    let c31 = m.i32(31);
    let mut own = HashSet::new();

    if !wide {
        let reached = m.reached();
        let mut hits: Vec<(usize, u32, usize, usize)> = Vec::new();
        for (k, blk) in m.blocks.iter().enumerate() {
            if !reached[k] {
                continue;
            }
            for &p in &blk.phis {
                if m.insts[p as usize].ty != i32t {
                    continue;
                }
                let Op::Phi(inc) = &m.insts[p as usize].op else { continue };
                if inc.len() != 2 {
                    continue;
                }
                let has_zero = inc.iter().any(|&(v, _)| m.int_value(v) == Some(0));
                let inc_step = inc.iter().find_map(|&(v, _)| {
                    let V::Inst(id) = v else { return None };
                    let Op::Bin(Bin::Add, a, b) = m.insts[id as usize].op else { return None };
                    if (a == V::Inst(p) && m.int_value(b) == Some(1)) || (b == V::Inst(p) && m.int_value(a) == Some(1)) {
                        Some(id)
                    } else {
                        None
                    }
                });
                if !has_zero || inc_step.is_none() {
                    continue;
                }
                for (x, xblk) in m.blocks.iter().enumerate() {
                    if !reached[x] {
                        continue;
                    }
                    let Some(Term::CondBr(V::Inst(cond), t, f)) = xblk.term else { continue };
                    let Op::Cmp(cp, lhs, rhs) = m.insts[cond as usize].op else { continue };
                    let rhs_is_4 = m.int_value(rhs) == Some(4);
                    let lhs_is_inst = matches!(lhs, V::Inst(_));
                    if lhs_is_inst && rhs_is_4 {
                        if cp == pred::EQ && f == k {
                            hits.push((k, p, x, t));
                        } else if cp == pred::IULT && t == k {
                            hits.push((k, p, x, f));
                        }
                    }
                }
            }
        }
        if hits.len() != 1 {
            return Err("not four rounds of 32");
        }
        let (k, p, x, out) = hits[0];
        if m.blocks[k].phis.len() != 1 {
            return Err("not four rounds of 32");
        }
        m.blocks[x].term = Some(Term::Br(out));
        m.blocks[k].phis.retain(|&id| id != p);
        m.insts[p as usize].op = Op::Bin(Bin::LShr, local, c5);
        m.blocks[k].body.insert(0, p);
    }

    let mut lane_insts = Vec::new();
    let reached = m.reached();
    for b in 0..m.blocks.len() {
        if !reached[b] {
            continue;
        }
        for &i in &m.blocks[b].body {
            if Some(i) == skip_inst {
                continue;
            }
            let Some(op) = dx_op_name(m, i) else { continue };
            if op.starts_with("flattenedThreadIdInGroup") {
                m.insts[i as usize].op = if wide { Op::Bin(Bin::Add, local, c0) } else { Op::Bin(Bin::And, local, c31) };
                own.insert(i);
            } else if op.starts_with("threadIdInGroup") || op.starts_with("threadId") {
                return Err("another number of the thread");
            } else if op == "waveGetLaneIndex" {
                lane_insts.push(i);
            }
        }
    }

    // `waveGetLaneIndex`: only allowed when every use is `lshr %lane, 31`.
    for j in lane_insts {
        for (b, blk) in m.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            if let Some(Term::CondBr(c, _, _)) = blk.term
                && c == V::Inst(j)
            {
                return Err("threads speak to each other: waveGetLaneIndex");
            }
            for &u in blk.phis.iter().chain(&blk.body) {
                let mut uses_j = false;
                for_each_operand(&m.insts[u as usize].op, |v| {
                    if v == V::Inst(j) {
                        uses_j = true;
                    }
                });
                if uses_j {
                    let ok = matches!(m.insts[u as usize].op, Op::Bin(Bin::LShr, a, b) if a == V::Inst(j) && m.int_value(b) == Some(31));
                    if !ok {
                        return Err("threads speak to each other: waveGetLaneIndex");
                    }
                }
            }
        }
        m.insts[j as usize].op = Op::Bin(Bin::And, local, c31);
    }

    prune(m);
    Ok(own)
}

fn differ(m: &Module, cfg: &Cfg, seeds: &HashSet<u32>) -> HashSet<u32> {
    let mut var = seeds.clone();
    let mut changed = true;
    while changed {
        changed = false;
        for &k in &cfg.rpo {
            for &i in m.blocks[k].phis.iter().chain(&m.blocks[k].body) {
                if var.contains(&i) {
                    continue;
                }
                let mut bad = false;
                for_each_operand(&m.insts[i as usize].op, |v| {
                    if let V::Inst(id) = v
                        && var.contains(&id)
                    {
                        bad = true;
                    }
                });
                if !bad && let Op::Phi(inc) = &m.insts[i as usize].op && inc.len() > 1 {
                    let stop = cfg.idom[k];
                    let mut st: Vec<usize> = inc.iter().map(|&(_, p)| p).collect();
                    let mut seen = HashSet::new();
                    while let Some(x) = st.pop() {
                        if !seen.insert(x) {
                            continue;
                        }
                        if cfg.cond[x].is_some_and(|c| var.contains(&c)) {
                            bad = true;
                            break;
                        }
                        if x != stop {
                            st.extend_from_slice(&cfg.pred[x]);
                        }
                    }
                }
                if bad {
                    var.insert(i);
                    changed = true;
                }
            }
        }
    }
    var
}

fn one_piece(m: &Module) -> Module {
    let mut g = m.clone();
    let mut hit = 0usize;
    for b in 0..g.blocks.len() {
        let Some(Term::CondBr(V::Inst(c), t, f)) = g.blocks[b].term else { continue };
        if t == f {
            continue;
        }
        let Op::Cmp(cp, lhs, rhs) = g.insts[c as usize].op else { continue };
        if (cp != pred::EQ && cp != pred::NE) || g.int_value(rhs) != Some(0) {
            continue;
        }
        let V::Inst(x) = lhs else { continue };
        if matches!(g.insts[x as usize].op, Op::Bin(Bin::LShr, _, shift) if g.int_value(shift) == Some(29)) {
            g.blocks[b].term = Some(Term::Br(if cp == pred::EQ { t } else { f }));
            hit += 1;
        }
    }
    if hit > 0 {
        prune(&mut g);
    }
    g
}

fn is_same_wave_op(op: &str, m: &Module, args: &[V]) -> bool {
    if op.starts_with("waveReadLaneFirst")
        || op == "waveAnyTrue"
        || op == "waveAllTrue"
        || op.starts_with("waveActiveBit")
        || op.starts_with("quadReadLaneAt")
    {
        return true;
    }
    if op.starts_with("waveActiveOp") {
        return matches!(args.get(2).and_then(|&v| m.int_value(v)), Some(2 | 3));
    }
    false
}

fn together(m: &mut Module, own: &HashSet<u32>, assume: bool, keep: bool) -> Result<usize, &'static str> {
    let cfg = Cfg::build(m);
    let mut asks = Vec::new();
    for &k in &cfg.rpo {
        for &i in &m.blocks[k].body {
            if let Some(op) = dx_op_name(m, i)
                && (op.starts_with("wave") || op.starts_with("quad"))
            {
                asks.push((k, i));
            }
        }
    }
    if asks.is_empty() {
        return Ok(0);
    }
    let var = differ(m, &cfg, own);
    let mut alone: Option<HashSet<u32>> = None;
    let mut taken = 0usize;
    let mut stay = HashSet::new();

    for &(_, i) in &asks {
        let Op::Call(fid, ref args) = m.insts[i as usize].op else { continue };
        let op = m.funcs[fid as usize].name.strip_prefix("dx.op.").unwrap_or("");
        if !is_same_wave_op(op, m, args) {
            return Err("threads speak to each other: unsupported wave/quad op");
        }
        if let Some(&V::Inst(val_id)) = args.get(1)
            && var.contains(&val_id)
        {
            let al = alone.get_or_insert_with(|| {
                let g = one_piece(m);
                let gcfg = Cfg::build(&g);
                differ(&g, &gcfg, own)
            });
            if al.contains(&val_id) {
                return Err("threads speak to each other: value differs across group");
            }
            if !assume {
                return Err(SEVERAL);
            }
            taken += 1;
            if keep {
                if !op.starts_with("waveReadLaneFirst") {
                    return Err("threads speak to each other: non-readLaneFirst differs");
                }
                stay.insert(i);
            }
        }
    }

    for (k, i) in asks {
        if stay.contains(&i) {
            continue;
        }
        let val = match &m.insts[i as usize].op {
            Op::Call(_, args) => args[1],
            _ => continue,
        };
        sub(m, V::Inst(i), val);
        m.blocks[k].body.retain(|&x| x != i);
    }
    prune(m);
    Ok(taken)
}

fn no_emergencies(m: &mut Module) {
    let cfg = Cfg::build(m);
    let mut exits_to_fold = Vec::new();
    for &h in &cfg.rpo {
        let back: Vec<usize> = cfg.pred[h].iter().copied().filter(|&p| cfg.dm(h, p)).collect();
        if back.is_empty() {
            continue;
        }
        let mut body = HashSet::new();
        body.insert(h);
        let mut st = back;
        while let Some(x) = st.pop() {
            if body.insert(x) {
                st.extend_from_slice(&cfg.pred[x]);
            }
        }
        let mut exits = Vec::new();
        for &x in &body {
            for &y in &cfg.succ[x] {
                if !body.contains(&y) {
                    exits.push((x, y));
                }
            }
        }
        if exits.len() <= 1 {
            continue;
        }
        for (x, y) in exits {
            let Some(Term::CondBr(V::Inst(c), t, f)) = m.blocks[x].term else { continue };
            if t != y || !m.blocks[y].body.is_empty() {
                continue;
            }
            let is_ugt_255 = matches!(m.insts[c as usize].op, Op::Cmp(pred::IUGT, V::Inst(_), rhs) if m.int_value(rhs) == Some(255));
            if is_ugt_255 {
                exits_to_fold.push((x, f));
            }
        }
    }
    if !exits_to_fold.is_empty() {
        for (x, other) in exits_to_fold {
            m.blocks[x].term = Some(Term::Br(other));
        }
        prune(m);
    }
}

fn last_words(m: &mut Module) -> Result<(V, usize, [V; 3]), &'static str> {
    let cfg = Cfg::build(m);
    let mut emits: Vec<(usize, usize, u32)> = Vec::new();
    let mut ends = Vec::new();
    for &k in &cfg.rpo {
        if matches!(m.blocks[k].term, Some(Term::Ret)) {
            ends.push(k);
        }
        for (n, &i) in m.blocks[k].body.iter().enumerate() {
            if dx_op_name(m, i) == Some("emitIndices") {
                emits.push((k, n, i));
            }
        }
    }
    if ends.len() != 1 {
        return Err("not one end");
    }
    let end = ends[0];
    if emits.is_empty() {
        return Err("no emitIndices");
    }
    let prim = match &m.insts[emits[0].2 as usize].op {
        Op::Call(_, args) if args.len() >= 5 => args[1],
        _ => return Err("malformed emitIndices"),
    };
    for &(_, _, i) in &emits[1..] {
        let Op::Call(_, ref args) = m.insts[i as usize].op else { return Err("malformed emitIndices") };
        if args[1] != prim {
            return Err("the numbers are said for more than one triangle");
        }
    }
    let top_emit = emits
        .iter()
        .filter(|&&(k, _, _)| cfg.dm(k, end) && emits.iter().all(|&(x, _, _)| cfg.dm(k, x)))
        .min_by_key(|&&(_, n, _)| n)
        .copied()
        .ok_or("the numbers are not noughts first")?;
    let is_all_zero = match &m.insts[top_emit.2 as usize].op {
        Op::Call(_, args) => (2..5).all(|idx| m.int_value(args[idx]) == Some(0)),
        _ => false,
    };
    if !is_all_zero {
        return Err("the numbers are not noughts first");
    }
    let top = top_emit.0;
    let mut said: HashMap<usize, [V; 3]> = HashMap::new();
    for &(k, _, i) in &emits {
        if let Op::Call(_, ref args) = m.insts[i as usize].op {
            said.insert(k, [args[2], args[3], args[4]]);
        }
    }

    let c0 = m.i32(0);
    let i32t = m.int(32);
    // Construct SSA phis lazily for each component c in 0..3.
    let mut memo: HashMap<(usize, usize), V> = HashMap::new();
    let mut phis: Vec<(u32, usize, Vec<(V, usize)>)> = Vec::new();
    let mut phi_idx: HashMap<u32, usize> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn out_val(
        c: usize,
        k: usize,
        top: usize,
        c0: V,
        i32t: Ty,
        cfg: &Cfg,
        said: &HashMap<usize, [V; 3]>,
        m: &mut Module,
        memo: &mut HashMap<(usize, usize), V>,
        phis: &mut Vec<(u32, usize, Vec<(V, usize)>)>,
        phi_idx: &mut HashMap<u32, usize>,
    ) -> V {
        if let Some(vals) = said.get(&k) {
            return vals[c];
        }
        into_val(c, k, top, c0, i32t, cfg, said, m, memo, phis, phi_idx)
    }

    #[allow(clippy::too_many_arguments)]
    fn into_val(
        c: usize,
        k: usize,
        top: usize,
        c0: V,
        i32t: Ty,
        cfg: &Cfg,
        said: &HashMap<usize, [V; 3]>,
        m: &mut Module,
        memo: &mut HashMap<(usize, usize), V>,
        phis: &mut Vec<(u32, usize, Vec<(V, usize)>)>,
        phi_idx: &mut HashMap<u32, usize>,
    ) -> V {
        if !cfg.dm(top, k) || k == top {
            return c0;
        }
        if let Some(&v) = memo.get(&(c, k)) {
            return v;
        }
        let p = &cfg.pred[k];
        if p.len() == 1 {
            let v = out_val(c, p[0], top, c0, i32t, cfg, said, m, memo, phis, phi_idx);
            memo.insert((c, k), v);
            return v;
        }
        let id = m.insts.len() as u32;
        m.insts.push(Inst { ty: i32t, op: Op::Phi(Vec::new()) });
        let v = V::Inst(id);
        memo.insert((c, k), v);
        let slot = phis.len();
        phis.push((id, k, Vec::new()));
        phi_idx.insert(id, slot);
        let mut inc = Vec::with_capacity(p.len());
        for &q in p {
            let val = out_val(c, q, top, c0, i32t, cfg, said, m, memo, phis, phi_idx);
            inc.push((val, q));
        }
        phis[slot].2 = inc;
        v
    }

    let mut three = [c0; 3];
    for c in 0..3 {
        three[c] = out_val(c, end, top, c0, i32t, &cfg, &said, m, &mut memo, &mut phis, &mut phi_idx);
    }

    // Simplify trivial phis.
    let mut alias: HashMap<u32, V> = HashMap::new();
    let real = |mut v: V, alias: &HashMap<u32, V>| {
        while let V::Inst(id) = v {
            match alias.get(&id) {
                Some(&next) => v = next,
                None => break,
            }
        }
        v
    };
    let mut alive: Vec<bool> = vec![true; phis.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for idx in 0..phis.len() {
            if !alive[idx] {
                continue;
            }
            let (id, _, ref inc) = phis[idx];
            let mut uniq: Option<V> = None;
            let mut multi = false;
            for &(v, _) in inc {
                let rv = real(v, &alias);
                if rv == V::Inst(id) {
                    continue;
                }
                match uniq {
                    None => uniq = Some(rv),
                    Some(u) if u == rv => {}
                    Some(_) => {
                        multi = true;
                        break;
                    }
                }
            }
            if !multi && let Some(u) = uniq {
                alias.insert(id, u);
                alive[idx] = false;
                changed = true;
            }
        }
    }
    for (idx, (id, k, inc)) in phis.into_iter().enumerate() {
        if !alive[idx] {
            continue;
        }
        let resolved: Vec<(V, usize)> = inc.into_iter().map(|(v, p)| (real(v, &alias), p)).collect();
        m.insts[id as usize].op = Op::Phi(resolved);
        m.blocks[k].phis.push(id);
    }
    for v in &mut three {
        *v = real(*v, &alias);
    }
    Ok((prim, end, three))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Fact {
    Bool(u32),
    Eq(V, V),
    Lt(V, V),
}

fn own_lane_val(m: &Module, mut v: V) -> V {
    while let V::Inst(id) = v {
        if dx_op_name(m, id).is_some_and(|op| op.starts_with("waveReadLaneFirst"))
            && let Op::Call(_, ref args) = m.insts[id as usize].op
        {
            v = args[1];
        } else {
            break;
        }
    }
    v
}

fn says(m: &Module, c: u32, truth: bool, known: &mut HashMap<Fact, bool>) {
    known.insert(Fact::Bool(c), truth);
    match m.insts[c as usize].op {
        Op::Cmp(cp, a, b) if matches!(cp, pred::EQ | pred::NE | pred::IULT | pred::IUGT | pred::IULE | pred::IUGE) => {
            let (mut a, mut b) = (own_lane_val(m, a), own_lane_val(m, b));
            if cp == pred::EQ || cp == pred::NE {
                if b < a {
                    std::mem::swap(&mut a, &mut b);
                }
                known.insert(Fact::Eq(a, b), truth == (cp == pred::EQ));
            } else {
                if cp == pred::IUGT || cp == pred::IULE {
                    std::mem::swap(&mut a, &mut b);
                }
                known.insert(Fact::Lt(a, b), truth == (cp == pred::IULT || cp == pred::IUGT));
            }
        }
        Op::Bin(Bin::And, V::Inst(a), V::Inst(b)) if truth => {
            says(m, a, true, known);
            says(m, b, true, known);
        }
        Op::Bin(Bin::Or, V::Inst(a), V::Inst(b)) if !truth => {
            says(m, a, false, known);
            says(m, b, false, known);
        }
        Op::Bin(Bin::Xor, V::Inst(a), b) if m.int_value(b) == Some(-1) || m.int_value(b) == Some(1) => {
            says(m, a, !truth, known);
        }
        Op::Bin(Bin::Xor, a, V::Inst(b)) if m.int_value(a) == Some(-1) || m.int_value(a) == Some(1) => {
            says(m, b, !truth, known);
        }
        _ => {}
    }
}

fn never_seen(m: &mut Module) -> usize {
    let cfg = Cfg::build(m);
    let mut in_loop = vec![false; cfg.n];
    for &k in &cfg.rpo {
        let mut st = cfg.succ[k].clone();
        let mut seen = HashSet::new();
        while let Some(x) = st.pop() {
            if x == k {
                in_loop[k] = true;
                break;
            }
            if seen.insert(x) {
                st.extend_from_slice(&cfg.succ[x]);
            }
        }
    }

    let c_i32_0 = m.i32(0);
    let c_f32_0 = m.f32(0);
    let c_i1_0 = m.bool(false);
    let i32t = m.int(32);
    let f32t = m.float();
    let i1t = m.int(1);

    let mut memo: HashMap<(usize, Option<usize>), HashMap<Fact, bool>> = HashMap::new();
    let facts_of = |x: usize, y: Option<usize>, memo: &mut HashMap<(usize, Option<usize>), HashMap<Fact, bool>>| -> HashMap<Fact, bool> {
        if let Some(f) = memo.get(&(x, y)) {
            return f.clone();
        }
        let mut known = HashMap::new();
        let edge = |a: usize, b: usize, known: &mut HashMap<Fact, bool>| {
            if let Some(Term::CondBr(V::Inst(c), t, f)) = m.blocks[a].term
                && t != f
                && !in_loop[a]
            {
                says(m, c, b == t, known);
            }
        };
        if let Some(y) = y {
            edge(x, y, &mut known);
        }
        let mut q = x;
        while cfg.idom[q] != q && cfg.idom[q] != usize::MAX {
            if cfg.pred[q].len() == 1 {
                edge(cfg.pred[q][0], q, &mut known);
            }
            q = cfg.idom[q];
        }
        memo.insert((x, y), known.clone());
        known
    };

    let mut uses: HashMap<u32, Vec<(usize, Option<usize>)>> = HashMap::new();
    for &k in &cfg.rpo {
        for &i in &m.blocks[k].phis {
            if let Op::Phi(inc) = &m.insts[i as usize].op {
                for &(v, p) in inc {
                    if let V::Inst(id) = v {
                        uses.entry(id).or_default().push((p, Some(k)));
                    }
                }
            }
        }
        for &i in &m.blocks[k].body {
            for_each_operand(&m.insts[i as usize].op, |v| {
                if let V::Inst(id) = v {
                    uses.entry(id).or_default().push((k, None));
                }
            });
        }
        if let Some(Term::CondBr(V::Inst(c), _, _)) = m.blocks[k].term {
            uses.entry(c).or_default().push((k, None));
        }
    }

    let mut updates: Vec<(u32, Vec<(V, usize)>)> = Vec::new();
    let mut gone = 0usize;
    for &k in &cfg.rpo {
        if in_loop[k] {
            continue;
        }
        for &i in &m.blocks[k].phis {
            let ty = m.insts[i as usize].ty;
            let zero = if ty == i32t {
                c_i32_0
            } else if ty == f32t {
                c_f32_0
            } else if ty == i1t {
                c_i1_0
            } else {
                continue;
            };
            let Some(u_list) = uses.get(&i) else { continue };
            if u_list.is_empty() {
                continue;
            }
            let Op::Phi(inc) = &m.insts[i as usize].op else { continue };
            let mut new_inc = Vec::with_capacity(inc.len());
            let mut changed = false;
            for &(mut v, p) in inc {
                if matches!(v, V::Inst(_)) {
                    let way = facts_of(p, Some(k), &mut memo);
                    let dead = u_list.iter().all(|&(ux, uy)| {
                        let uf = facts_of(ux, uy, &mut memo);
                        uf.iter().any(|(q, &t)| way.get(q).is_some_and(|&wt| wt != t))
                    });
                    if dead {
                        v = zero;
                        gone += 1;
                        changed = true;
                    }
                }
                new_inc.push((v, p));
            }
            if changed {
                updates.push((i, new_inc));
            }
        }
    }
    for (i, new_inc) in updates {
        m.insts[i as usize].op = Op::Phi(new_inc);
    }
    gone
}

fn needed(m: &mut Module, effect: impl Fn(&Module, u32) -> bool, narrow: bool) -> Result<(), &'static str> {
    if narrow {
        while never_seen(m) > 0 {}
    }
    let cfg = Cfg::build(m);
    let exit = cfg.n;
    let mut cd: Vec<Vec<usize>> = vec![Vec::new(); cfg.n];
    for &b in &cfg.rpo {
        if cfg.succ[b].len() > 1 {
            for &s in &cfg.succ[b] {
                let mut x = s;
                while x != cfg.pdom[b] && x != exit && x != usize::MAX {
                    if !cd[x].contains(&b) {
                        cd[x].push(b);
                    }
                    let next = cfg.pdom[x];
                    if next == x {
                        break;
                    }
                    x = next;
                }
            }
        }
    }

    let mut def_block = vec![usize::MAX; m.insts.len()];
    for &k in &cfg.rpo {
        for &i in m.blocks[k].phis.iter().chain(&m.blocks[k].body) {
            def_block[i as usize] = k;
        }
    }

    let mut live = vec![false; m.insts.len()];
    let mut branch = vec![false; cfg.n];
    let mut st: Vec<u32> = Vec::new();

    let decide = |b: usize, branch: &mut [bool], st: &mut Vec<u32>| {
        let mut q = vec![b];
        while let Some(cur) = q.pop() {
            if branch[cur] {
                continue;
            }
            branch[cur] = true;
            if let Some(c) = cfg.cond[cur] {
                st.push(c);
            }
            for &d in &cd[cur] {
                if !branch[d] {
                    q.push(d);
                }
            }
        }
    };
    let take = |k: usize, branch: &mut [bool], st: &mut Vec<u32>| {
        let mut q = cd[k].clone();
        while let Some(cur) = q.pop() {
            if branch[cur] {
                continue;
            }
            branch[cur] = true;
            if let Some(c) = cfg.cond[cur] {
                st.push(c);
            }
            for &d in &cd[cur] {
                if !branch[d] {
                    q.push(d);
                }
            }
        }
    };

    for &k in &cfg.rpo {
        for &i in &m.blocks[k].body {
            if effect(m, i) {
                live[i as usize] = true;
                for_each_operand(&m.insts[i as usize].op, |v| {
                    if let V::Inst(id) = v {
                        st.push(id);
                    }
                });
                take(k, &mut branch, &mut st);
            }
        }
    }
    while let Some(id) = st.pop() {
        if live[id as usize] || def_block[id as usize] == usize::MAX {
            continue;
        }
        live[id as usize] = true;
        let k = def_block[id as usize];
        for_each_operand(&m.insts[id as usize].op, |v| {
            if let V::Inst(op_id) = v {
                st.push(op_id);
            }
        });
        take(k, &mut branch, &mut st);
        if let Op::Phi(inc) = &m.insts[id as usize].op {
            for &(_, p) in inc {
                take(p, &mut branch, &mut st);
                if cfg.succ[p].len() > 1 {
                    decide(p, &mut branch, &mut st);
                }
            }
        }
    }

    for &k in &cfg.rpo {
        m.blocks[k].phis.retain(|&i| live[i as usize]);
        m.blocks[k].body.retain(|&i| live[i as usize]);
        if cfg.succ[k].len() > 1 && !branch[k] {
            let pdom = cfg.pdom[k];
            if pdom == exit || pdom == usize::MAX {
                return Err("branch has no post-dominator");
            }
            m.blocks[k].term = Some(Term::Br(pdom));
        }
    }
    prune(m);
    Ok(())
}

fn mark_nonuniform_heap_handles(m: &mut Module, seed: u32) {
    let cfg = Cfg::build(m);
    let mut seeds = HashSet::new();
    seeds.insert(seed);
    let var = differ(m, &cfg, &seeds);
    let t_true = m.bool(true);
    for &k in &cfg.rpo {
        for &i in &m.blocks[k].body {
            if dx_op_name(m, i) == Some("createHandleFromHeap")
                && let Op::Call(_, ref mut args) = m.insts[i as usize].op
                && args.len() >= 4
                && let V::Inst(idx) = args[1]
                && var.contains(&idx)
            {
                args[3] = t_true;
            }
        }
    }
}

// ---- Vertex and Corners shader builders ---------------------------------------------------------

fn build_vertex(orig: &Shader, wide: bool, assume: bool) -> Result<Vec<u8>, &'static str> {
    let mut s = orig.clone();
    drop_ops(&mut s.m, |op| op == "setMeshOutputCounts" || op == "emitIndices");

    let entry = s.entry;
    let i32t = s.t.i32;
    let c0 = s.m.i32(0);
    let c0_i8 = s.m.i8(0);
    let undef_i32 = s.m.undef(i32t);
    let c127 = s.m.i32(127);
    let c7 = s.m.i32(7);

    // Insert SV_VertexID load and corner/group decomposition at the top of entry.
    let corner_id = call_dx_op_at(&mut s.m, entry, 0, "loadInput.i32", Attr::ReadNone, i32t, 4, &[c0, c0, c0_i8, undef_i32]);
    let corner_of = push_inst_at(&mut s.m, entry, 1, i32t, Op::Bin(Bin::And, corner_id, c127));
    let corner_group = push_inst_at(&mut s.m, entry, 2, i32t, Op::Bin(Bin::LShr, corner_id, c7));

    // Replace groupId(0) with corner_group.
    let reached = s.m.reached();
    let mut grp_insts = Vec::new();
    for (b, blk) in s.m.blocks.iter().enumerate() {
        if !reached[b] {
            continue;
        }
        for &i in &blk.body {
            if dx_op_name(&s.m, i).is_some_and(|op| op.starts_with("groupId")) {
                let Op::Call(_, ref args) = s.m.insts[i as usize].op else { continue };
                if args.get(1).and_then(|&v| s.m.int_value(v)) != Some(0) {
                    return Err("the group has a second number");
                }
                grp_insts.push((b, i));
            }
        }
    }
    for (b, i) in grp_insts {
        sub(&mut s.m, V::Inst(i), corner_group);
        s.m.blocks[b].body.retain(|&x| x != i);
    }

    let own = unround(&mut s.m, wide, corner_of, None)?;

    // Rewrite storeVertexOutput.<suf>(171, sig_id, row, col, val, vidx) -> storeOutput.<suf>(5, sig_id, row, col, val).
    let reached = s.m.reached();
    let mut stores = Vec::new();
    for (b, blk) in s.m.blocks.iter().enumerate() {
        if !reached[b] {
            continue;
        }
        for &i in &blk.body {
            if let Some(op) = dx_op_name(&s.m, i)
                && let Some(suf) = op.strip_prefix("storeVertexOutput.")
            {
                stores.push((i, suf.to_owned()));
            }
        }
    }
    let void = s.t.void;
    for (i, suf) in stores {
        let old_args = match &s.m.insts[i as usize].op {
            Op::Call(_, args) if args.len() >= 5 => args[1..5].to_vec(),
            _ => return Err("malformed storeVertexOutput"),
        };
        let f = declare_dx_op(&mut s.m, &format!("storeOutput.{suf}"), Attr::NoUnwind, void, &old_args);
        let V::Func(fid) = f else { unreachable!() };
        let mut new_args = Vec::with_capacity(5);
        new_args.push(s.m.i32(5));
        new_args.extend(old_args);
        s.m.insts[i as usize].op = Op::Call(fid, new_args);
    }

    together(&mut s.m, &own, assume, false)?;
    needed(&mut s.m, |m, inst| dx_op_name(m, inst).is_some_and(|op| op.starts_with("storeOutput.")), false)?;

    let V::Inst(corner_id_num) = corner_id else { unreachable!() };
    mark_nonuniform_heap_handles(&mut s.m, corner_id_num);

    s.mesh = None;
    s.threads = None;
    s.prims.clear();
    s.wave_size = None;
    s.pixel = false;
    s.inputs = vec![SigElement {
        name: "SV_VertexID".into(),
        index: 0,
        kind: 1,
        comp: 5,
        interp: 0,
        row: Some(0),
        col: 0,
        cols: 1,
        usage: 1,
        half: false,
    }];
    s.m.compact_decls(&mut s.main);
    s.forget_unused_flags();
    Ok(s.finish_container())
}

/// The program for the corners' numbers, and what it reads ([`Pair::reads`]).
#[allow(clippy::type_complexity)]
fn build_corners(orig: &Shader, wide: bool, assume: bool) -> Result<(Vec<u8>, Vec<(u32, u32, u8)>), &'static str> {
    let mut s = orig.clone();
    drop_ops(&mut s.m, |op| op == "setMeshOutputCounts" || op.starts_with("storeVertexOutput"));

    let entry = s.entry;
    let i32t = s.t.i32;
    let tri_of = call_dx_op_at(&mut s.m, entry, 0, "flattenedThreadIdInGroup.i32", Attr::ReadNone, i32t, 96, &[]);
    let V::Inst(tri_of_id) = tri_of else { unreachable!() };

    let own = unround(&mut s.m, wide, tri_of, Some(tri_of_id))?;
    prune(&mut s.m);
    together(&mut s.m, &own, assume, true)?;
    no_emergencies(&mut s.m);

    let (prim, end_block, three) = last_words(&mut s.m)?;

    // Find or insert groupId(0).
    let reached = s.m.reached();
    let mut grp: Option<V> = None;
    for (b, blk) in s.m.blocks.iter().enumerate() {
        if !reached[b] {
            continue;
        }
        for &i in &blk.body {
            if dx_op_name(&s.m, i).is_some_and(|op| op.starts_with("groupId")) {
                let Op::Call(_, ref args) = s.m.insts[i as usize].op else { continue };
                if args.get(1).and_then(|&v| s.m.int_value(v)) != Some(0) {
                    return Err("the group has a second number");
                }
                if grp.is_none() {
                    grp = Some(V::Inst(i));
                }
            }
        }
    }
    let grp = match grp {
        Some(g) => g,
        None => {
            let c0 = s.m.i32(0);
            call_dx_op_at(&mut s.m, entry, 1, "groupId.i32", Attr::ReadNone, i32t, 94, &[c0])
        }
    };

    drop_ops(&mut s.m, |op| op == "emitIndices");

    // Emit corners epilogue at end_block:
    //   slot = cbuffer(b1, space7)[0].x
    //   start = rawBufferLoad(t0, space7, (slot << 5) | 8).x
    //   rawBufferStore(u0, space7, ((grp * 384 + prim * 3 + start) << 2), (grp<<7)+v0, +v1, +v2)
    let c0 = s.m.i32(0);
    let c1 = s.m.i32(1);
    let c2 = s.m.i32(2);
    let c3 = s.m.i32(3);
    let c4 = s.m.i32(4);
    let c5 = s.m.i32(5);
    let c7 = s.m.i32(7);
    let c8 = s.m.i32(8);
    let c384 = s.m.i32(384);
    let b_false = s.m.bool(false);
    let undef_i32 = s.m.undef(i32t);
    let handle_ty = s.t.handle;
    let cbuf_ret_ty = s.t.cbuf_ret;
    let res_ret_ty = s.m.named_struct("dx.types.ResRet.i32", vec![i32t, i32t, i32t, i32t, i32t]);
    let void_ty = s.t.void;

    let cls_srv = s.m.i8(0);
    let cls_uav = s.m.i8(1);
    let cls_cbv = s.m.i8(2);
    let p_cbv = s.m.i32(13);
    let p_srv_raw = s.m.i32(11);
    let p_uav_raw = s.m.i32(4107);

    let bind_cb1 = s.m.aggregate(s.t.bind, &[c1, c1, c7, cls_cbv]);
    let props_cb1 = s.m.aggregate(s.t.props, &[p_cbv, c4]);
    let tri_c0 = call_dx_op_end(&mut s.m, end_block, "createHandleFromBinding", Attr::ReadNone, handle_ty, 217, &[bind_cb1, c1, b_false]);
    let tri_c1 = call_dx_op_end(&mut s.m, end_block, "annotateHandle", Attr::ReadNone, handle_ty, 216, &[tri_c0, props_cb1]);
    let tri_c2 = call_dx_op_end(&mut s.m, end_block, "cbufferLoadLegacy.i32", Attr::ReadOnly, cbuf_ret_ty, 59, &[tri_c1, c0]);
    let tri_slot = push_inst_end(&mut s.m, end_block, i32t, Op::Extract(tri_c2, 0));
    let tri_at0 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Shl, tri_slot, c5));
    let tri_at = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Or, tri_at0, c8));

    let bind_t0 = s.m.aggregate(s.t.bind, &[c0, c0, c7, cls_srv]);
    let props_t0 = s.m.aggregate(s.t.props, &[p_srv_raw, c0]);
    let tri_a0 = call_dx_op_end(&mut s.m, end_block, "createHandleFromBinding", Attr::ReadNone, handle_ty, 217, &[bind_t0, c0, b_false]);
    let tri_a1 = call_dx_op_end(&mut s.m, end_block, "annotateHandle", Attr::ReadNone, handle_ty, 216, &[tri_a0, props_t0]);
    let mask_1 = s.m.i8(1);
    let tri_a2 = call_dx_op_end(&mut s.m, end_block, "rawBufferLoad.i32", Attr::ReadOnly, res_ret_ty, 139, &[tri_a1, tri_at, undef_i32, mask_1, c4]);
    let tri_start = push_inst_end(&mut s.m, end_block, i32t, Op::Extract(tri_a2, 0));

    let tri_g = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Mul, grp, c384));
    let tri_k = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Mul, prim, c3));
    let tri_s1 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Add, tri_g, tri_k));
    let tri_s2 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Add, tri_s1, tri_start));
    let tri_s3 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Shl, tri_s2, c2));
    let tri_b = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Shl, grp, c7));
    let tri_w0 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Add, tri_b, three[0]));
    let tri_w1 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Add, tri_b, three[1]));
    let tri_w2 = push_inst_end(&mut s.m, end_block, i32t, Op::Bin(Bin::Add, tri_b, three[2]));

    let bind_u0 = s.m.aggregate(s.t.bind, &[c0, c0, c7, cls_uav]);
    let props_u0 = s.m.aggregate(s.t.props, &[p_uav_raw, c0]);
    let tri_u0 = call_dx_op_end(&mut s.m, end_block, "createHandleFromBinding", Attr::ReadNone, handle_ty, 217, &[bind_u0, c0, b_false]);
    let tri_u1 = call_dx_op_end(&mut s.m, end_block, "annotateHandle", Attr::ReadNone, handle_ty, 216, &[tri_u0, props_u0]);
    let mask_7 = s.m.i8(7);
    let _ = call_dx_op_end(
        &mut s.m,
        end_block,
        "rawBufferStore.i32",
        Attr::NoUnwind,
        void_ty,
        140,
        &[tri_u1, tri_s3, undef_i32, tri_w0, tri_w1, tri_w2, undef_i32, mask_7, c4],
    );

    needed(&mut s.m, |m, inst| dx_op_name(m, inst).is_some_and(|op| op.starts_with("rawBufferStore.")), true)?;
    mark_nonuniform_heap_handles(&mut s.m, tri_of_id);

    // Inspect remaining live bindings and ensure corners::signature() serves every one of them.
    let reached = s.m.reached();
    let mut have: BTreeSet<(u32, u32, u8)> = BTreeSet::new();
    let mut has_wave_read_lane_first = false;
    for (b, blk) in s.m.blocks.iter().enumerate() {
        if !reached[b] {
            continue;
        }
        for &i in &blk.body {
            let Some(op) = dx_op_name(&s.m, i) else { continue };
            if op == "createHandleFromBinding" {
                let Op::Call(_, ref args) = s.m.insts[i as usize].op else { continue };
                let Some(bind) = args.get(1).and_then(|&v| res_bind_of(&s.m, v)) else {
                    return Err("unknown binding in corners");
                };
                have.insert(bind);
            } else if op.starts_with("waveReadLaneFirst") {
                has_wave_read_lane_first = true;
            } else if op.starts_with("texture") || op.starts_with("sample") {
                // (Shiraz: it runs in front of the list with the draw, and of the barriers in that which have a texture ready.)
                return Err("the numbers want a texture");
            }
        }
    }
    // (Shiraz: this renderer binds it by a root signature of its own, made from what the mesh program reads. Nothing but reads comes here.)
    let mine = [(0, 7, 0), (0, 7, 1), (1, 7, 2)];
    let reads = |&(_, space, class): &(u32, u32, u8)| {
        class == 0 && matches!(space, ROOT_CBV_SPACE | TABLE_SPACE) || class == 2 && matches!(space, ROOT_CBV_SPACE | USER_DATA_SPACE)
    };
    if have.iter().any(|b| !mine.contains(b) && !reads(b)) {
        return Err("the numbers want other bindings");
    }
    let read: Vec<_> = have.iter().filter(|b| !mine.contains(b)).copied().collect();
    if !have.contains(&(0, USER_DATA_SPACE, 2)) {
        s.user_data = 0;
    }

    // Prune Shader resource tables to ONLY what remains live in `have`, plus space 7.
    s.samplers = 0;
    s.table_samplers.clear();
    s.table_uavs.clear();
    s.root_uavs.clear();
    s.root_cbvs.retain(|&(slot, _)| have.contains(&(u32::from(slot), ROOT_CBV_SPACE, 2)));
    s.root_srvs.retain(|&(slot, _)| have.contains(&(u32::from(slot), ROOT_CBV_SPACE, 0)));
    s.table_srvs.retain(|t| have.contains(&(u32::from(t.0), TABLE_SPACE, 0)));
    s.extra_bindings = vec![
        ExtraBinding { kind: ExtraKind::SrvRaw, space: 7, register: 0, size: 0 },
        ExtraBinding { kind: ExtraKind::UavRaw, space: 7, register: 0, size: 0 },
        ExtraBinding { kind: ExtraKind::Cbv, space: 7, register: 1, size: 4 },
    ];

    s.mesh = None;
    s.threads = Some([128, 1, 1]);
    s.inputs.clear();
    s.outputs.clear();
    s.prims.clear();
    s.pixel = false;
    s.wave_size = has_wave_read_lane_first.then_some(32);
    s.flags |= flags::RAW_BUFFERS;
    s.m.compact_decls(&mut s.main);
    s.forget_unused_flags();
    Ok((s.finish_container(), read))
}
