use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlmElem {
    Integer,
    Float,
    Boolean,
    String,
    Any,
}

impl AlmElem {
    pub fn kind(self) -> i32 {
        match self {
            AlmElem::Integer => ALM_ARG_INT,
            AlmElem::Float => ALM_ARG_FLOAT,
            AlmElem::Boolean => ALM_ARG_BOOL,
            AlmElem::String => ALM_ARG_STRING,
            AlmElem::Any => ALM_ARG_ANY,
        }
    }
}

pub const ALM_ARG_NONE: i32 = -1;
pub const ALM_ELEM_TABLE: u8 = 5;
pub const ALM_ELEM_UNDECIDED: u8 = 6;

#[macro_export]
macro_rules! define_alm_kinds {
    ($(
        $const_name:ident = $id:literal => {
            elem: $elem:ident,
            esize: $esize:literal,
            short: $short:literal,
            words: $words:literal,
            table: $table:literal $(,)?
        }
    ),* $(,)?) => {
        $( pub const $const_name: i32 = $id; )*

        pub fn arg_kind_of(elem: &AlmElem) -> i32 {
            match elem {
                $( AlmElem::$elem => $const_name, )*
            }
        }

        pub fn elem_of_kind(kind: i32) -> Option<AlmElem> {
            match kind {
                $( $const_name => Some(AlmElem::$elem), )*
                _ => None,
            }
        }

        pub const fn arg_kind_esize(kind: i32) -> usize {
            match kind {
                $( $const_name => $esize, )*
                _ => 8,
            }
        }

        pub const fn arg_kind_short(kind: i32) -> &'static str {
            match kind {
                $( $const_name => $short, )*
                _ => "unknown",
            }
        }

        pub const fn arg_kind_words(kind: i32) -> &'static str {
            match kind {
                $( $const_name => $words, )*
                _ => "integers (64-bit)",
            }
        }

        pub const fn arg_kind_table(kind: i32) -> &'static str {
            match kind {
                $( $const_name => $table, )*
                _ => "Table<Integer>",
            }
        }
    };
}

define_alm_kinds! {
    ALM_ARG_INT = 0 => {
        elem: Integer,
        esize: 8,
        short: "int",
        words: "integers (64-bit)",
        table: "Table<Integer>",
    },
    ALM_ARG_FLOAT = 1 => {
        elem: Float,
        esize: 8,
        short: "float",
        words: "numbers (64-bit floats)",
        table: "Table<Float>",
    },
    ALM_ARG_BOOL = 2 => {
        elem: Boolean,
        esize: 1,
        short: "bool",
        words: "booleans ('true'/'false')",
        table: "Table<Boolean>",
    },
    ALM_ARG_STRING = 3 => {
        elem: String,
        esize: 8,
        short: "string",
        words: "strings (any word)",
        table: "Table<String>",
    },
    ALM_ARG_ANY = 4 => {
        elem: Any,
        esize: 16,
        short: "any",
        words: "int, float, bool, or string words",
        table: "Table<Any>",
    },
}

pub const STR_KEY_TAG: i64 = i64::MIN;

pub const EMPTY_STR_KEY: i64 = str_key_of_bytes(b"");

#[inline]
pub fn is_str_key(index: i64) -> bool {
    (index & (3i64 << 62)) == STR_KEY_TAG
}

pub const fn str_key_of_bytes(bytes: &[u8]) -> i64 {
    let mut h: u64 = 14695981039346656037;
    let mut i: usize = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(1099511628211);
        i += 1;
    }
    (STR_KEY_TAG as u64 | (h & 0x3FFF_FFFF_FFFF_FFFF)) as i64
}

#[inline]
pub fn any_pack(tag: i32, payload: u64) -> i128 {
    ((tag as i64 as i128) << 64) | (payload as i128)
}

#[inline]
pub fn any_tag(v: i128) -> i32 {
    (v >> 64) as i32
}

#[inline]
pub fn any_payload(v: i128) -> u64 {
    v as u64
}

/// The nil cell — tag NONE, payload 0. The value a read proven absent
/// carries under --nil=minimal; nothing mints it yet (Card 13b lands the
/// encoding, 13d mints). Rewrites once under NaN64.
pub const ALM_ANY_NIL: i128 = (ALM_ARG_NONE as i64 as i128) << 64;

pub enum AnyWord {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str,
}

pub fn classify_word(w: &[u8]) -> AnyWord {
    if let Ok(s) = std::str::from_utf8(w) {
        if let Ok(v) = s.parse::<i64>() {
            return AnyWord::Int(v);
        }
        if let Ok(v) = s.parse::<f64>() {
            return AnyWord::Float(v);
        }
        match s {
            "true" => return AnyWord::Bool(true),
            "false" => return AnyWord::Bool(false),
            _ => {}
        }
    }
    AnyWord::Str
}

pub fn alm_any_pack(tag: i32, payload: u64) -> i128 {
    any_pack(tag, payload)
}

pub const ALM_TABLE_SIZE: usize = 56;
pub const ALM_TABLE_DATA_OFFSET: usize = 0;
pub const ALM_TABLE_LEN_OFFSET: usize = 8;
pub const ALM_TABLE_RESERVE_OFFSET: usize = 16;
pub const ALM_TABLE_ESIZE_OFFSET: usize = 24;
pub const ALM_TABLE_MODE_OFFSET: usize = 32;
pub const ALM_TABLE_CONTAINS_TABLES_OFFSET: usize = 33;
pub const ALM_TABLE_ELEM_KIND_OFFSET: usize = 34;
pub const ALM_TABLE_LEN_POLICY_OFFSET: usize = 35;
pub const ALM_TABLE_DETACHED_OFFSET: usize = 36;
pub const ALM_TABLE_SPARSE_MAP_OFFSET: usize = 40;
pub const ALM_TABLE_BORDER_OFFSET: usize = 48;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawAlmTable {
    pub data: *mut u8,
    pub len: i64,
    pub reserve: usize,
    pub esize: usize,
    pub mode: u8,
    pub contains_tables: u8,
    pub elem_kind: u8,
    pub len_policy: u8,
    pub detached: u8,
    pub sparse_map: *mut HashMap<i64, u128>,
    pub border: i64,
}

const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(
        size_of::<RawAlmTable>() == ALM_TABLE_SIZE,
        "AlmTable must stay the 56-byte ABI"
    );

    macro_rules! assert_abi_offsets {
        ($( $field:ident == $off:expr ),* $(,)?) => {
            $( assert!(offset_of!(RawAlmTable, $field) == $off); )*
        };
    }

    assert_abi_offsets! {
        data == ALM_TABLE_DATA_OFFSET,
        len == ALM_TABLE_LEN_OFFSET,
        reserve == ALM_TABLE_RESERVE_OFFSET,
        esize == ALM_TABLE_ESIZE_OFFSET,
        mode == ALM_TABLE_MODE_OFFSET,
        contains_tables == ALM_TABLE_CONTAINS_TABLES_OFFSET,
        elem_kind == ALM_TABLE_ELEM_KIND_OFFSET,
        len_policy == ALM_TABLE_LEN_POLICY_OFFSET,
        detached == ALM_TABLE_DETACHED_OFFSET,
        sparse_map == ALM_TABLE_SPARSE_MAP_OFFSET,
        border == ALM_TABLE_BORDER_OFFSET,
    }
};

pub const TABLE_FLAG_SPARSE: u8 = 0x01;
pub const TABLE_FLAG_ELEM_KIND_SHIFT: u8 = 1;
pub const TABLE_FLAG_ELEM_KIND_MASK: u8 = 0x07;
pub const TABLE_FLAG_CONTAINS_TABLES: u8 = 0x80;
pub const TABLE_FLAG_LEN_RUN: u8 = 0x10;
pub const TABLE_FLAG_BASE1: u8 = 0x20;

#[repr(u8)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LenPolicy {
    #[default]
    Reserve = 0,
    RunBase0 = 1,
    RunBase1 = 2,
}

pub type AlmExec = unsafe extern "C" fn(args: *mut RawAlmTable) -> *mut RawAlmTable;
pub type AlmTblNew = unsafe extern "C" fn(esize: usize, flags: u8) -> *mut RawAlmTable;
pub type AlmTblSet = unsafe extern "C" fn(t: *mut RawAlmTable, index: i64, val: *const u8);
pub type AlmTblSetAny = unsafe extern "C" fn(t: *mut RawAlmTable, index: i64, val: i128);
pub type AlmTblGet =
    unsafe extern "C" fn(t: *mut RawAlmTable, index: i64, dst: *mut u8, esize: usize);
pub type AlmTblFree = unsafe extern "C" fn(t: *mut RawAlmTable);
pub type AlmStrIntern = unsafe extern "C" fn(s: *const u8, len: usize) -> *const u8;
pub type AlmArgKind = unsafe extern "C" fn() -> i32;
