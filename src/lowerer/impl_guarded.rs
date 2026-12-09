//! The guarded value (Card 20 — nil-presence-design §2, the lead's
//! finalized sheet, Q12 CLOSED): ONE pure lowerer helper on existing
//! primitives — `table_has` + `less(0, has)` + `Branch` + the plain
//! `table_get` in `present_bb` + the consumer's absent path in
//! `absent_bb` + `bridges::phi(repr_of(&ty), …)` in `join_bb` (the
//! `Stmt::If` machinery's shape). ZERO new IR variants, ZERO new
//! runtime symbols. The evaluation-order contract is the card's law:
//! `obj` and `key` lower ONCE before the branch (both arms consume
//! them), and an EAGER consumer's sibling lowers before the branch too —
//! obj, key, sibling, probe — so Lua side effects ride source order.
//! Nothing lowers inside the diamond's arms: both consumers mint from
//! already-lowered registers, so the arms carry no scopes, no bindings,
//! and no arm-temp planning of their own (the statement-level frees
//! emit after the join, which dominates both arms).

use super::*;

/// The consumer half of the guarded value: what `present_bb` does with
/// the typed load, what `absent_bb` mints, and the join phi's repr.
/// The phi is the consumer's own output type — Bool for the eq-scalar
/// face (the comparison's answer), Any for the box-on-exit face (the
/// dynamic cell the value crosses as).
pub(super) enum GuardedConsumer<'a> {
    /// eq-scalar (`t[j] == 0` / `t[j] ~= 0`): the sibling lowered
    /// EAGERLY before the branch (source order); present compares the
    /// plain typed load against it; absent bakes the nil comparison's
    /// own answer — false for `==`, true for `~=` — sound because the
    /// sibling is never nil at runtime (the walk's gate: a pinned
    /// scalar or a table value).
    EqScalar { sibling: &'a Expr, negate: bool },
    /// box-on-exit (`print(t[j])`, the `Table<Any>` store's RHS):
    /// present packs the plain typed load (localized to the exit site;
    /// the source table stays 100% unboxed), absent mints the nil value
    /// (ALM_ANY_NIL) — the zero-fill miss never leaves the typed world.
    BoxAny,
}

impl<'a> IrLowerer<'a> {
    pub(super) fn lower_guarded_read(
        &mut self,
        read: &Expr,
        consumer: GuardedConsumer<'_>,
        reg: RegId,
    ) -> Result<TypedReg, LowerError> {
        let Expr::Index { obj, key, .. } = read else {
            panic!(
                "the guarded value lowers a bracket read — the walk \
                 records Expr::Index only (Field stays out, the str lane)"
            );
        };
        // obj and key lower ONCE, before the branch — both arms consume
        // them, and a second lowering would double side effects.
        let t_any = self.lower_expr(obj, None)?.reg;
        let key = self.lower_index_key(key)?;
        let target_ty = self.elem_face_of(obj)?;
        let t_reg = ptr_of(t_any)?;
        // the eager sibling rides source order: obj, key, sibling, probe
        let sibling = match &consumer {
            GuardedConsumer::EqScalar { sibling, .. } => Some(self.lower_expr(sibling, None)?.reg),
            GuardedConsumer::BoxAny => None,
        };
        // the presence call — the probe's own mint (Card 17), an i64
        // bool, repr-independent — and the branch: 0 < has IS present.
        let has = self.next_reg();
        self.emit(bridges::table_has(Reg::new(has), t_reg, key));
        let zero = self.next_reg();
        self.emit(bridges::load_int(Reg::new(zero), 0));
        let cond = self.next_reg();
        self.cmp3(bridges::less::<Int>, cond, Reg::new(zero), Reg::new(has));
        let present_bb = self.new_block();
        let absent_bb = self.new_block();
        let join_bb = self.new_block();
        self.terminate(Terminator::Branch {
            cond: Reg::new(cond),
            true_block: present_bb,
            false_block: absent_bb,
        });
        // present: the plain typed get — the cell the probe just proved
        // present — and the consumer's present path.
        self.current_block = present_bb;
        let load_reg = self.next_reg();
        let load = self.table_get(load_reg, t_reg, key, &target_ty);
        let (present_end, present_val, joined) = match &consumer {
            GuardedConsumer::EqScalar { negate, .. } => {
                let cmp = self.next_reg();
                match ord_pair(
                    load,
                    sibling.expect(
                        "the eq-scalar consumer carries its sibling — the eq \
                     arm built it beside the recorded read",
                    ),
                )? {
                    OrdPair::II(a, b) => self.cmp3(bridges::eq, cmp, a, b),
                    OrdPair::FF(a, b) => self.cmp3(bridges::eq, cmp, a, b),
                    OrdPair::BB(a, b) => self.cmp3(bridges::eq, cmp, a, b),
                    OrdPair::SS(a, b) => self.cmp3(bridges::eq, cmp, a, b),
                    OrdPair::PP(a, b) => self.cmp3(bridges::eq, cmp, a, b),
                    OrdPair::AA(a, b) => self.cmp3(bridges::eq, cmp, a, b),
                }
                let val = if *negate {
                    let n = self.next_reg();
                    self.emit(bridges::not(Reg::new(n), Reg::new(cmp)));
                    AnyReg::Bool(Reg::new(n))
                } else {
                    AnyReg::Bool(Reg::new(cmp))
                };
                (present_bb, val, RegKind::Bool)
            }
            GuardedConsumer::BoxAny => {
                let boxed = self.pack_any(load)?;
                (present_bb, boxed, RegKind::Any)
            }
        };
        self.terminate(Terminator::Jump(join_bb));
        // absent: the consumer's nil answer.
        self.current_block = absent_bb;
        let absent_reg = self.next_reg();
        let absent_val = match &consumer {
            GuardedConsumer::EqScalar { negate, .. } => {
                self.emit(bridges::load_bool(Reg::new(absent_reg), *negate));
                AnyReg::Bool(Reg::new(absent_reg))
            }
            GuardedConsumer::BoxAny => {
                self.emit(bridges::load_any_nil(Reg::new(absent_reg)));
                AnyReg::Any(Reg::new(absent_reg))
            }
        };
        self.terminate(Terminator::Jump(join_bb));
        // join: the phi in the consumer's own repr.
        self.current_block = join_bb;
        self.emit(bridges::phi(
            joined,
            reg,
            vec![(present_end, present_val), (absent_bb, absent_val)],
        ));
        Ok(match joined {
            RegKind::Bool => TypedReg {
                reg: AnyReg::Bool(Reg::new(reg)),
                ty: Ty::Bool,
            },
            _ => TypedReg {
                reg: AnyReg::Any(Reg::new(reg)),
                ty: Ty::Any,
            },
        })
    }
}
