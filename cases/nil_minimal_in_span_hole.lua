-- nil_minimal_in_span_hole — the in-span hole, pinned (Card 23; Q4's
-- named law; pack-d1.md §5.3's receipt).
--
-- The amortized growth tail (and the reserve hole) are unwritten dense
-- span slots: a dynamic read landing inside one answers PRESENT and
-- loads the zeroed cell — A1 F2 (a never-written cell and a written
-- zero are bit-identical), a dialect law NO surface closes
-- (in-span-hole, the catalog's no-closes entry). The ctor {7, 11}
-- amortizes its span to 8 slots, so keys 2..7 ride the tail; j is
-- driven to 4. The faces, one per printed line:
--   print(t[4])     — the const key PROVES absent (13d): nil on the
--                     default, 0 under --nil=zero; the Luas say nil.
--   print(t[j])     — the SAME slot, dynamic key: the span predicate
--                     answers PRESENT and the zeroed cell loads — 0 on
--                     EVERY alm surface (the hole); the Luas say nil.
--   t[j] == 0       — the eq-scalar face: the present path loads the
--                     zero and 0 == 0 answers true (the Luas: false).
--   t[j] == t[j]    — the two-probe face: both present, 0 == 0's true —
--                     agreeing with the Luas' nil == nil by parity.
--   print(t[100])   — the out-of-span control: proven absent on the
--                     default (nil), zero-rendered under --nil=zero.
--   print(b[k])     — the Table<Bool> tail face: the zeroed byte is
--                     the zero type of Boolean, false — the Luas say
--                     nil. The same hole, one element kind over.
-- On --nil=zero the first and fifth lines fall under the re-homed
-- zero-render-absent law while the hole lines fall under in-span-hole;
-- the anchored full-shape pin locks all six lines against drift under
-- the single in-span-hole pardon this case carries (the lead's grant).
-- The base-1 twin is byte-identical (measured): t[4] shifts to t[5]
-- and maps to the same internal slot, the loop constant never moves,
-- and the tail answer is slot-independent — shift: on is the clean
-- shape; a --@ base-exact marker would split the const and dynamic
-- faces onto different internal slots.
local t = {7, 11}
local j = 0
while j < 4 do j = j + 1 end
print(t[4])
print(t[j])
print(t[j] == 0)
print(t[j] == t[j])
print(t[100])
local b = {true, false}
local k = 0
while k < 4 do k = k + 1 end
print(b[k])
