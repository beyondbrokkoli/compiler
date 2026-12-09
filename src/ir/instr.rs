use super::cell::{
    CellGet, CmpRegs, MoveRegs, NumRegs, NumRegsRhs, PackRegs, PhiRegs, StoreAttrs, TableKey,
    UnaryNum,
};
use super::reg::{Any, BlockId, Bool, Float, Int, Ptr, Reg, RegId, RegKind, Str, StrKey, TypedReg};
use crate::shape::{LayoutVerdict, Ty};

pub mod bridges;

#[derive(Debug, Clone)]
pub enum Terminator {
    Jump(BlockId),
    Branch {
        cond: Reg<Bool>,
        true_block: BlockId,
        false_block: BlockId,
    },
    Halt,
    Return(Reg<Ptr>),
}

#[derive(Debug, Clone)]
pub enum Instr {
    LoadInt {
        target: Reg<Int>,
        val: i64,
    },
    StrKey {
        target: Reg<StrKey>,
        s: Reg<Str>,
    },
    StrKeyConst {
        target: Reg<StrKey>,
        val: i64,
    },
    LoadFloat {
        target: Reg<Float>,
        val: f64,
    },
    LoadBool {
        target: Reg<Bool>,
        val: bool,
    },
    LoadAnyZero {
        target: Reg<Any>,
    },
    LoadAnyNil {
        target: Reg<Any>,
    },
    LoadString {
        target: Reg<Str>,
        val: String,
    },
    StrLen {
        target: Reg<Int>,
        s: Reg<Str>,
    },
    StrConcat {
        target: Reg<Str>,
        l: Reg<Str>,
        r: Reg<Str>,
    },
    AssertGuard {
        cond: Reg<Bool>,
        msg: Reg<Str>,
    },
    ErrorRaise {
        msg: Reg<Str>,
    },
    StrToNumber {
        target: Reg<Int>,
        s: Reg<Str>,
    },
    AnyLen {
        target: Reg<Int>,
        source: Reg<Any>,
    },
    TableLen {
        target: Reg<Int>,
        table: Reg<Ptr>,
    },
    AnyPack {
        target: Reg<Any>,
        source: PackRegs,
    },
    LoadNull {
        target: Reg<Ptr>,
    },
    BindArgs {
        target: Reg<Ptr>,
    },
    Move(MoveRegs),

    TableNew {
        target: Reg<Ptr>,
        elem: Ty,
        flags: u8,
    },
    TableBorderSet {
        target: Reg<Ptr>,
        count: i64,
    },
    TableGet(CellGet),
    // Tier 3a: the guarded load — the same cell get, with the runtime's
    // zero-fill misses swapped for the Lua-worded fatal. Minted only in
    // bridges.rs (the sole-mint law) for reads the walk recorded as
    // trap_reads (numeric-pair consumers of an Indeterminate read,
    // --nil=minimal).
    TableGetTrap(CellGet),
    // Tier 3b-iv: the store-face twin of the guarded load — the same
    // cell get with the runtime's zero-fill misses swapped for the
    // store-face fatal ("cannot store nil into a typed table"). Minted
    // only in bridges.rs (the sole-mint law) for store RHS reads the
    // walk recorded as trap_store_reads (a homogeneous destination,
    // --nil=minimal): the fatal fires on the READ, before any store
    // lands — the plain get's zero-fill would poison the destination.
    TableGetTrapStore(CellGet),
    // Tier 3b-i: the presence probe — the split-presence row's i1
    // check. Answers PRESENCE, never a value (the zero-fill set's
    // complement — Card 16's predicate read as its other face), so no
    // CellRepr generic: presence is repr-independent, every elem face
    // and both key lanes ride. Minted only in bridges.rs (the
    // sole-mint law) for eq operands the walk recorded as probe_reads
    // (the nil literal's sibling, --nil=minimal).
    TableHas {
        target: Reg<Int>,
        table: Reg<Ptr>,
        key: TableKey,
    },
    TableReserve {
        table: Reg<Ptr>,
        bound: Reg<Int>,
    },
    TableReserveWidened {
        table: Reg<Ptr>,
        bound: Reg<Int>,
        offset: Reg<Int>,
    },
    TableSetFast {
        table: Reg<Ptr>,
        key: Reg<Int>,
        value: TypedReg,
        attrs: StoreAttrs,
        layout: LayoutVerdict,
        cont: BlockId,
    },
    TableSet {
        table: Reg<Ptr>,
        key: TableKey,
        value: TypedReg,
        attrs: StoreAttrs,
        keeps: Vec<Reg<Ptr>>,
    },
    TableFree {
        table: Reg<Ptr>,
    },
    TableFreeExcept {
        table: Reg<Ptr>,
        keeps: Vec<Reg<Ptr>>,
    },
    TableFreeDetached {
        table: Reg<Ptr>,
    },
    TableFreeDetachedKeep {
        table: Reg<Ptr>,
        keeps: Vec<Reg<Ptr>>,
    },

    SysAllocCount {
        target: Reg<Int>,
    },

    SysExecCount {
        target: Reg<Int>,
    },

    AsyncCreate {
        target: Reg<Int>,
        lib: Reg<Ptr>,
    },
    AsyncResume {
        target: Reg<Int>,
        handle: Reg<Int>,
        args: Reg<Ptr>,
    },
    AsyncYield {
        target: Reg<Int>,
        value: Reg<Int>,
    },
    AsyncStatus {
        target: Reg<Str>,
        handle: Reg<Int>,
    },
    AsyncClose {
        target: Reg<Int>,
        handle: Reg<Int>,
    },

    FfiLoad {
        target: Reg<Ptr>,
        path: Reg<Ptr>,
    },
    FfiArgKind {
        target: Reg<Int>,
        lib: Reg<Ptr>,
    },
    FfiCall {
        lib: Reg<Ptr>,
        sym: String,
        arg: Reg<Ptr>,
    },

    Add(NumRegs),
    Sub(NumRegs),
    Mul(NumRegs),
    Sitofp {
        target: Reg<Float>,
        source: Reg<Int>,
    },
    Div {
        target: Reg<Float>,
        left: Reg<Float>,
        right: Reg<Float>,
    },
    IntDiv(NumRegsRhs),
    Mod(NumRegsRhs),
    Neg(UnaryNum),
    Less(CmpRegs),
    Leq(CmpRegs),
    Geq(CmpRegs),
    Eq(CmpRegs),
    Not {
        target: Reg<Bool>,
        source: Reg<Bool>,
    },

    Phi(PhiRegs),

    Print {
        operands: Vec<(RegId, Ty)>,
    },
}

#[derive(Debug, Clone)]
pub struct Instruction(Instr);

impl Instruction {
    pub fn view(&self) -> &Instr {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceLoc {
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone)]
pub struct DbgBind {
    pub after: usize,
    pub name: String,
    pub reg: RegId,
    pub kind: RegKind,
    pub loc: Option<SourceLoc>,
    pub param: Option<u32>,
}
