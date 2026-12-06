use super::*;

#[derive(Clone)]
struct LaneFrame {
    loop_id: NodeId,
    guard: String,
    pre_header: BTreeSet<String>,
    nested: BTreeSet<String>,
    guard_assigned: bool,
    guard_shadow: bool,
    shadowed: BTreeSet<String>,
    entry_const: Option<i64>,
    entry_lb: Option<i64>,
}

impl LaneFrame {
    fn guard_live(&self) -> bool {
        !self.guard_assigned && !self.guard_shadow
    }
}

type LaneSnapshot = Vec<(bool, bool, BTreeSet<String>)>;

fn snapshot(frames: &[LaneFrame]) -> LaneSnapshot {
    frames
        .iter()
        .map(|f| (f.guard_assigned, f.guard_shadow, f.shadowed.clone()))
        .collect()
}

fn restore(frames: &mut [LaneFrame], saved: &LaneSnapshot) {
    for (f, s) in frames.iter_mut().zip(saved) {
        f.guard_shadow = s.1;
        f.shadowed = s.2.clone();
    }
}

#[derive(Clone)]
struct ConstEnv {
    bindings: BTreeMap<String, Option<i64>>,
    shadows: Vec<BTreeMap<String, Option<Option<i64>>>>,
}

impl ConstEnv {
    fn new() -> Self {
        ConstEnv {
            bindings: BTreeMap::new(),
            shadows: vec![BTreeMap::new()],
        }
    }

    fn get(&self, name: &str) -> Option<i64> {
        self.bindings.get(name).copied().flatten()
    }

    fn declare(&mut self, name: &str, init: Option<i64>) {
        let prev = self.bindings.get(name).copied();
        self.shadows
            .last_mut()
            .expect("the root block never closes")
            .insert(name.to_string(), prev);
        self.bindings.insert(name.to_string(), init);
    }

    fn assign(&mut self, name: &str) {
        self.bindings.insert(name.to_string(), None);
    }

    fn enter_block(&mut self) {
        self.shadows.push(BTreeMap::new());
    }

    fn exit_block(&mut self) {
        let Some(lifted) = self.shadows.pop() else {
            return;
        };
        for (name, prev) in lifted {
            match prev {
                Some(state) => {
                    self.bindings.insert(name, state);
                }
                None => {
                    self.bindings.remove(&name);
                }
            }
        }
    }
}

type PlanSets = (BTreeSet<String>, BTreeSet<String>, Option<i64>);

struct LaneSink<'a> {
    plans: &'a BTreeMap<NodeId, PlanSets>,
    row_values: &'a BTreeSet<NodeId>,
    fast: BTreeMap<NodeId, FastStoreElig>,
    ctor: BTreeMap<NodeId, BTreeSet<NodeId>>,
    break_loops: BTreeSet<NodeId>,
    other_writes: BTreeSet<String>,
    fill_proofs: BTreeMap<String, super::super::facts::FillProof>,
    index_base: i64,
    claims: BTreeMap<(NodeId, String), LaneClaims>,
    row_stored: BTreeSet<String>,
    loop_depth: u32,
    active_loops: Vec<NodeId>,
    completed: Vec<(String, NodeId, BTreeSet<NodeId>)>,
    late_assigned: BTreeSet<NodeId>,
}

#[derive(Default)]
struct LaneClaims {
    shapes: BTreeSet<KeyShape>,
    minted: Vec<(NodeId, i64)>,
    poisoned: bool,
}

impl Analyzer {
    pub(super) fn mint_fast_lane(&mut self, stmts: &[Stmt]) {
        let sets: BTreeMap<NodeId, PlanSets> = self
            .layout
            .reserve_plans
            .iter()
            .map(|(&id, p)| {
                (
                    id,
                    (
                        p.pre_header.iter().cloned().collect(),
                        p.nested.iter().cloned().collect(),
                        p.entry_lb,
                    ),
                )
            })
            .collect();
        let mut sink = LaneSink {
            plans: &sets,
            row_values: &self.own.row_value_stores,
            fast: BTreeMap::new(),
            ctor: BTreeMap::new(),
            claims: BTreeMap::new(),
            row_stored: BTreeSet::new(),
            loop_depth: 0,
            active_loops: Vec::new(),
            completed: Vec::new(),
            late_assigned: BTreeSet::new(),
            index_base: self.surface.index_base(),
            break_loops: BTreeSet::new(),
            other_writes: BTreeSet::new(),
            fill_proofs: BTreeMap::new(),
        };
        scan_stmts(stmts, &mut Vec::new(), &mut ConstEnv::new(), &mut sink);
        for (loop_id, hits) in sink.ctor {
            if let Some(plan) = self.layout.reserve_plans.get_mut(&loop_id) {
                plan.ctor_reserves = hits;
            }
        }
        let mut key_offsets: BTreeMap<NodeId, Option<i64>> = BTreeMap::new();
        for ((loop_id, _), rec) in &sink.claims {
            if rec.poisoned {
                continue;
            }
            for (_, k) in &rec.minted {
                let entry = key_offsets.entry(*loop_id).or_insert(None);
                if entry.is_none_or(|current| *k > current) {
                    *entry = Some(*k);
                }
            }
        }
        let mut claim_counts: BTreeMap<String, usize> = BTreeMap::new();
        for (_, base) in sink.claims.keys() {
            *claim_counts.entry(base.clone()).or_default() += 1;
        }
        for ((loop_id, base), rec) in &sink.claims {
            if rec.poisoned {
                continue;
            }
            let starts_at_phys_zero = self.surface.index_base() == 1
                && self
                    .layout
                    .reserve_plans
                    .get(loop_id)
                    .and_then(|p| p.entry_lb)
                    .is_some_and(|lb| {
                        !rec.minted.is_empty() && rec.minted.iter().all(|(_, k)| lb + *k == 0)
                    });
            let no_break = !sink.break_loops.contains(loop_id);
            let sole_writer = claim_counts.get(base).copied().unwrap_or(0) == 1
                && !sink.row_stored.contains(base)
                && !sink.other_writes.contains(base);
            let scalar = !rec.minted.is_empty()
                && rec
                    .minted
                    .iter()
                    .all(|(s, _)| sink.fast.get(s).is_some_and(|e| !e.row_reserve));
            if starts_at_phys_zero && no_break && sole_writer && scalar {
                sink.fill_proofs.insert(
                    base.clone(),
                    crate::shape::FillProof {
                        starts_at_phys_zero,
                        no_break,
                        sole_writer,
                        scalar,
                    },
                );
            }
        }
        self.layout.fill_proofs = sink.fill_proofs;
        for (loop_id, max_k) in key_offsets {
            if let Some(plan) = self.layout.reserve_plans.get_mut(&loop_id) {
                plan.key_offset = max_k;
            }
        }
        self.layout.fast_stores = sink.fast;
    }
}

enum Sighting {
    FallThrough,
    Decline,
    Collapse,
}

impl LaneSink<'_> {
    fn poison(&mut self, loop_id: NodeId, base: &str) {
        let rec = self.claims.entry((loop_id, base.to_string())).or_default();
        if rec.poisoned {
            return;
        }
        let dead = std::mem::take(&mut rec.minted);
        rec.poisoned = true;
        for (stmt_id, _) in dead {
            self.fast.remove(&stmt_id);
        }
    }

    fn book_sighting(&mut self, loop_id: NodeId, base: &str, shape: KeyShape) -> Sighting {
        let rec = self.claims.entry((loop_id, base.to_string())).or_default();
        if rec.poisoned {
            return Sighting::Decline;
        }
        if !rec.shapes.insert(shape) {
            return Sighting::Decline;
        }
        if rec.shapes.len() > 1 {
            let dead = std::mem::take(&mut rec.minted);
            rec.poisoned = true;
            for (stmt_id, _) in dead {
                self.fast.remove(&stmt_id);
            }
            return Sighting::Collapse;
        }
        Sighting::FallThrough
    }

    fn note_late_assignment(&mut self, name: &str) {
        let victims: Vec<NodeId> = self
            .completed
            .iter()
            .filter(|(guard, loop_id, enclosing)| {
                guard == name
                    && !self.late_assigned.contains(loop_id)
                    && enclosing.iter().any(|e| self.active_loops.contains(e))
            })
            .map(|(_, loop_id, _)| *loop_id)
            .collect();
        for loop_id in victims {
            self.late_assigned.insert(loop_id);
            let bases: Vec<String> = self
                .claims
                .keys()
                .filter(|(l, _)| *l == loop_id)
                .map(|(_, b)| b.clone())
                .collect();
            for base in bases {
                self.poison(loop_id, &base);
            }
        }
    }
}

fn scan_stmts(
    stmts: &[Stmt],
    frames: &mut Vec<LaneFrame>,
    env: &mut ConstEnv,
    sink: &mut LaneSink,
) {
    for stmt in stmts {
        scan_stmt(stmt, frames, env, sink);
    }
}

fn scan_stmt(stmt: &Stmt, frames: &mut Vec<LaneFrame>, env: &mut ConstEnv, sink: &mut LaneSink) {
    match stmt {
        Stmt::LocalDecl { names, exprs, .. } => {
            for expr in exprs {
                scan_expr(expr, sink);
            }
            for (name, expr) in names.iter().zip(exprs.iter()) {
                if let Expr::TableCtor { entries, .. } = expr
                    && entries.iter().any(|(k, _)| {
                        !matches!(
                            k,
                            CtorKey::Const {
                                positional: true,
                                ..
                            }
                        )
                    })
                {
                    sink.other_writes.insert(name.clone());
                }
            }
            for (idx, name) in names.iter().enumerate() {
                let init = match exprs.get(idx) {
                    Some(Expr::Integer { value, .. }) => Some(*value),
                    _ => None,
                };
                if !matches!(exprs.get(idx), Some(Expr::TableCtor { entries, .. }) if entries.is_empty())
                {
                    sink.row_stored.insert(name.clone());
                }
                env.declare(name, init);
                for frame in frames.iter_mut() {
                    if frame.guard == *name {
                        frame.guard_shadow = true;
                    }
                    frame.shadowed.insert(name.clone());
                }
            }
        }
        Stmt::Assignment { name, expr, .. } => {
            scan_expr(expr, sink);
            if !matches!(expr, Expr::TableCtor { entries, .. } if entries.is_empty()) {
                sink.row_stored.insert(name.clone());
            }
            env.assign(name);
            for frame in frames.iter_mut() {
                if frame.guard == *name {
                    frame.guard_assigned = true;
                }
            }
            sink.note_late_assignment(name);
        }
        Stmt::IndexAssign {
            obj, key, value, ..
        } => {
            scan_expr(obj, sink);
            scan_expr(key, sink);
            scan_expr(value, sink);
            let is_ctor = matches!(value, Expr::TableCtor { .. });
            let row_kind = is_ctor || sink.row_values.contains(&stmt.id());
            claim_store(stmt.id(), obj, key, row_kind, frames, sink);
            if !sink.fast.contains_key(&stmt.id())
                && let Some(base) = get_base_identifier(obj)
            {
                sink.other_writes.insert(base.clone());
            }
            if is_ctor && let Some(base) = get_base_identifier(obj) {
                for frame in frames.iter().rev() {
                    if frame.nested.contains(base) {
                        sink.ctor
                            .entry(frame.loop_id)
                            .or_default()
                            .insert(stmt.id());
                        break;
                    }
                }
            }
        }
        Stmt::While {
            condition, body, ..
        } => {
            scan_expr(condition, sink);
            let enclosing: BTreeSet<NodeId> = sink.active_loops.iter().copied().collect();
            let plan_guard = extract_guard(condition)
                .filter(|_| sink.plans.contains_key(&stmt.id()))
                .map(|(g, _)| g.to_string());
            let mut pushed = false;
            if let Some(guard) = plan_guard.as_deref()
                && let Some((pre_header, nested, entry_lb)) = sink.plans.get(&stmt.id())
            {
                frames.push(LaneFrame {
                    loop_id: stmt.id(),
                    guard: guard.to_string(),
                    pre_header: pre_header.clone(),
                    nested: nested.clone(),
                    guard_assigned: false,
                    guard_shadow: false,
                    shadowed: BTreeSet::new(),
                    entry_const: env.get(guard),
                    entry_lb: *entry_lb,
                });
                pushed = true;
            }
            sink.loop_depth += 1;
            sink.active_loops.push(stmt.id());
            scan_block(body, frames, env, sink);
            sink.active_loops.pop();
            sink.loop_depth -= 1;
            if pushed {
                frames.pop();
                sink.completed.push((
                    plan_guard.expect("pushed implies a guard"),
                    stmt.id(),
                    enclosing,
                ));
            }
        }
        Stmt::Do { body, .. } => {
            scan_block(body, frames, env, sink);
        }
        Stmt::If {
            condition,
            then_body,
            else_body,
            ..
        } => {
            scan_expr(condition, sink);
            let saved = snapshot(frames);
            let saved_env = env.clone();
            let mut then_frames = frames.clone();
            let mut then_env = env.clone();
            scan_stmts(then_body, &mut then_frames, &mut then_env, sink);
            let mut else_frames = frames.clone();
            let mut else_env = env.clone();
            scan_stmts(else_body, &mut else_frames, &mut else_env, sink);
            for (i, frame) in frames.iter_mut().enumerate() {
                frame.guard_assigned =
                    saved[i].0 || then_frames[i].guard_assigned || else_frames[i].guard_assigned;
            }
            restore(frames, &saved);
            *env = saved_env;
            let names: Vec<String> = env.bindings.keys().cloned().collect();
            for name in names {
                let t = then_env.bindings.get(&name).copied().flatten();
                let e = else_env.bindings.get(&name).copied().flatten();
                if t != e || t.is_none() {
                    env.assign(&name);
                }
            }
        }
        Stmt::Print { exprs, .. } => {
            for e in exprs {
                scan_expr(e, sink);
            }
        }
        Stmt::Expr { expr, .. } => scan_expr(expr, sink),
        Stmt::Return { value, .. } => {
            if let Some(e) = value {
                scan_expr(e, sink);
            }
        }
        Stmt::Break { .. } => {
            if let Some(frame) = frames.last() {
                sink.break_loops.insert(frame.loop_id);
            }
        }
    }
}

fn scan_block(
    stmts: &[Stmt],
    frames: &mut Vec<LaneFrame>,
    env: &mut ConstEnv,
    sink: &mut LaneSink,
) {
    let saved = snapshot(frames);
    env.enter_block();
    scan_stmts(stmts, frames, env, sink);
    for (frame, s) in frames.iter_mut().zip(&saved) {
        frame.guard_assigned = frame.guard_assigned || s.0;
    }
    restore(frames, &saved);
    env.exit_block();
}

fn claim_store(
    stmt_id: NodeId,
    obj: &Expr,
    key: &Expr,
    row_kind: bool,
    frames: &[LaneFrame],
    sink: &mut LaneSink,
) {
    let Some(base) = get_base_identifier(obj) else {
        return;
    };
    if matches!(obj, Expr::Identifier { .. }) {
        for frame in frames.iter().rev() {
            if guard_key_shape(key, &frame.guard, sink.index_base).is_none() {
                sink.poison(frame.loop_id, base);
            }
        }
    }
    for frame in frames.iter().rev() {
        if !frame.guard_live() {
            continue;
        }
        if sink.late_assigned.contains(&frame.loop_id) {
            continue;
        }
        let Some(shape) = guard_key_shape(key, &frame.guard, sink.index_base) else {
            continue;
        };
        let k_phys = match shape {
            KeyShape::Guard => -sink.index_base,
            KeyShape::GuardOffset(k) => k,
        };
        match sink.book_sighting(frame.loop_id, base, shape) {
            Sighting::Decline | Sighting::Collapse => continue,
            Sighting::FallThrough => {}
        }
        let first = frame.entry_const.or(frame.entry_lb);
        let admitted = matches!(first, Some(c) if c.checked_add(k_phys).is_some_and(|v| v >= 0));
        if !admitted {
            continue;
        }
        if row_kind && sink.row_stored.contains(base) {
            continue;
        }
        if row_kind && sink.loop_depth != 1 {
            continue;
        }
        if matches!(obj, Expr::Identifier { .. })
            && frame.pre_header.contains(base)
            && !frame.shadowed.contains(base)
        {
            sink.fast.insert(
                stmt_id,
                FastStoreElig {
                    loop_id: frame.loop_id,
                    table: base.clone(),
                    key: shape,
                    row_reserve: false,
                },
            );
            if let Some(rec) = sink.claims.get_mut(&(frame.loop_id, base.clone())) {
                rec.minted.push((stmt_id, k_phys));
            }
            if row_kind {
                sink.row_stored.insert(base.clone());
            }
            return;
        }
        if frame.nested.contains(base) && matches!(obj, Expr::Identifier { .. }) {
            sink.fast.insert(
                stmt_id,
                FastStoreElig {
                    loop_id: frame.loop_id,
                    table: base.clone(),
                    key: shape,
                    row_reserve: true,
                },
            );
            if let Some(rec) = sink.claims.get_mut(&(frame.loop_id, base.clone())) {
                rec.minted.push((stmt_id, k_phys));
            }
            if row_kind {
                sink.row_stored.insert(base.clone());
            }
            return;
        }
    }
    if row_kind && matches!(obj, Expr::Identifier { .. }) {
        sink.row_stored.insert(base.clone());
    }
}

fn scan_expr(expr: &Expr, sink: &mut LaneSink) {
    match expr {
        Expr::Function { params, body, .. } => {
            let saved_depth = sink.loop_depth;
            let saved_loops = std::mem::take(&mut sink.active_loops);
            sink.loop_depth = 0;
            let mut fresh = Vec::new();
            let mut env = ConstEnv::new();
            for p in params {
                env.declare(p, None);
            }
            scan_stmts(body, &mut fresh, &mut env, sink);
            sink.loop_depth = saved_depth;
            sink.active_loops = saved_loops;
        }
        Expr::TableCtor { entries, .. } => {
            for (k, v) in entries {
                if let CtorKey::Expr(ke) = k {
                    scan_expr(ke, sink);
                }
                scan_expr(v, sink);
            }
        }
        Expr::Index { obj, key, .. } => {
            scan_expr(obj, sink);
            scan_expr(key, sink);
        }
        Expr::BinaryOp { left, right, .. } => {
            scan_expr(left, sink);
            scan_expr(right, sink);
        }
        Expr::UnaryOp { expr, .. } => scan_expr(expr, sink),
        Expr::Field { obj, .. } => scan_expr(obj, sink),
        Expr::Call { callee, args, .. } => {
            scan_expr(callee, sink);
            for a in args {
                scan_expr(a, sink);
            }
        }
        Expr::Integer { .. }
        | Expr::Float { .. }
        | Expr::Boolean { .. }
        | Expr::String { .. }
        | Expr::Nil { .. }
        | Expr::Identifier { .. }
        | Expr::SysAllocCount { .. }
        | Expr::SysExecCount { .. }
        | Expr::FfiModule { .. }
        | Expr::AsyncModule { .. } => {}
    }
}
