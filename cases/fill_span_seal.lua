-- Card 29: the loop-exit written-extent seal — the honesty faces.
-- Card 28 put `len` under the stores' ownership (span_len, the read
-- predicates' bound) and paid for it with a per-store RMW in the fast
-- arm — a loop-carried memory dependence that defeated the fill
-- loops' auto-vectorization (the gauntlet: 1.94 s → 9.19 s). Card 29
-- moves the maintenance to the loop's exit for the claims whose
-- extent is statically derivable: the stores must be unconditional at
-- the body's top level, the base must be unread inside the loop (a
-- self-reading fill consults the RUNNING extent), the guard must
-- carry one uniform constant step, and the loop must not break. The
-- seal stamps extent = guard_final + (k + 1 - step) as a max, gated
-- on the loop-had-iterations test (entry < bound) — a never-run loop
-- leaves len untouched. This case pins the seal's honesty on every
-- face the rig can arbitrate; the fill loops here are the corpus's
-- first fast-store sites (the Card 22 census counted 0), so the case
-- is also the tripwire the arm class never had.
-- Faces: (1) the plain fill — the extent lands exactly on the last
-- written index + 1: t[7] present, t[8] absent; (2) the runtime-len
-- probe — t[j] + 1 with a variable key is Indeterminate (the walk
-- proves neither), the trap route reaches the runtime's len
-- predicate: under the default surface the trap dies the Lua-worded
-- fatal exactly where the plain get would zero-fill (the Luas die the
-- same death on the same line — the source's last statement), under
-- --nil=zero the plain get zero-fills and prints 1; (3) the dead
-- loop — entry 10 against bound 5 never runs a body, `entered` keeps
-- len at 0, d[0] answers absent; (4) the stride fill — step 2 puts
-- the extent on the last WRITTEN index + 1 (7, not the bound 8):
-- s[6] present, s[7] absent, and s[5] is the interior dense gap
-- INSIDE the extent — the walk's absent proof answers nil on the
-- default (the catalogued in-span-hole territory, its first corpus
-- exhibit under the narrowed predicate), the zero lane renders 0
-- (zero-render-absent); (5) the conditional store — the claim keeps
-- the in-arm maintenance (no seal), the never-taken if writes
-- nothing, c[0] and c[5] answer absent. The Luas agree with the
-- default surface on every printed line and fail the same final
-- statement; the zero lane splits are the catalogued
-- zero-render-absent law's. No # prints — the len-mode toggle keeps
-- every lane's output identical; under --len=run the fill stores
-- refuse the fast lane outright (choose_store_lane's Run-policy law)
-- and the checked lane maintains the same extents.
local t = {}
local i = 0
while i < 8 do
    t[i] = i * 2
    i = i + 1
end
print(t[7])
print(t[8])
local d = {}
local k = 10
while k < 5 do
    d[k] = 1
    k = k + 1
end
print(d[0])
local s = {}
local p = 0
while p < 8 do
    s[p] = p
    p = p + 2
end
print(s[6])
print(s[7])
print(s[5])
local c = {}
local flag = 5
local q = 0
while q < 6 do
    if flag == 6 then
        c[q] = q
    end
    q = q + 1
end
print(c[0])
print(c[5])
local j = 8
print(t[j] + 1)
