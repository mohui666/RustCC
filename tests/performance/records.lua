-- Aggregate keyed events, update an array of records and sort by score.
-- The event stream and its length are supplied to the interpreter at run time.
local seed, count = assert(tonumber(arg[1])), assert(tonumber(arg[2]))
local event = seed
local function next_value()
    event = (event * 1664525 + 1013904223) & 0xffffffff
    return event
end

local by_key, records = {}, {}
for i = 1, count do
    local sample = next_value()
    local key = (sample >> 12) % 4093
    local record = by_key[key]
    if not record then
        record = {key = key, score = 0, n = 0}
        records[#records + 1] = record
        by_key[key] = record
    end
    record.n = record.n + 1
    record.score = record.score + ((sample ~ i) & 65535)
end
table.sort(records, function(a, b)
    if a.score == b.score then return a.key < b.key end
    return a.score > b.score
end)
local total, checksum = 0, 0
for rank, r in ipairs(records) do
    checksum = (checksum + (r.key + 1) * rank + r.score * r.n) & 0xffffffff
    total = total + r.n
end
assert(total == count)
print(#records, records[1].key, checksum)
