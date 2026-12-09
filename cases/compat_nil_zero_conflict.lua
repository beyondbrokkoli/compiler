-- compat_nil_zero_conflict — the Q3 conflict law, pinned (Card 23).
--
-- The compat presets imply the default's --nil=minimal since the flip,
-- so an explicit --nil=zero beside ANY preset — alm, lua5.4, luajit —
-- refuses through PresetState's conflict machinery, order-independently
-- (the explicit flag and the preset conflict whichever order they meet
-- in; the message names the preset's implied flag either way). The law
-- is the coherence fix D1-rulings.md Q3 ratified: a compat preset must
-- not disagree with its compat target on absence. The program itself is
-- nil-trivial (written keys only) so the default lane agrees with the
-- Luas outright and the case grades the refusal lanes alone.
local t = {}
t[0] = 7
t[1] = 8
print(t[0])
print(t[1])
