# Caching

An action that has run before with the same inputs does not need to run again.
"The same inputs" is the entire difficulty.

## What a key covers

A `CacheKey` is a digest over:

- the argument vector, in order;
- every declared input, as a `(path, content digest)` pair, sorted by path;
- every declared output path, sorted and deduplicated;
- the environment *rules*.

Inputs may be added in any order — they are sorted before the key is produced,
so two callers that discovered the same inputs by different routes agree.

Input content is keyed by digest rather than by path alone. Moving a file and
editing it are therefore both misses, and two workspaces holding identical
content at identical paths share a key.

## What a key deliberately does not cover

The environment *rules* are covered; the *resolved* environment is not. If a
policy passes `PATH` through, the key moves when the policy changes and stays
put when the ambient `PATH` changes. Keying on the resolved value would make
every machine a cache island.

Nothing about when the entry was made is covered. A cache entry carrying a
timestamp would make two otherwise identical builds differ.

Anything not covered is an assertion that it does not matter. Getting one of
those assertions wrong is precisely how a build cache serves a stale answer, so
the covered set is written out explicitly in `CacheKeyBuilder` rather than
derived from whatever happens to be in scope at the call site.

`CacheKeyBuilder::for_action` will not guess. An input whose content was not
supplied is a `not_found`, because keying an action on content nobody looked at
would let an edited file hit the cache.

## Entries

A `CacheEntry` records the output manifest and the exit status. A failure entry
may not carry outputs: a failed action has nothing worth replaying, and storing
a half-written tree against one would let a later hit hand it back.

## The store

`ActionCache` is a bounded map with least-recently-used eviction. Reading an
entry counts as using it — an entry that keeps answering hits should not be
thrown out ahead of one nobody has touched since it was written. Re-inserting a
key counts as a use too, and needs no room, so rewriting an entry never evicts
anything.

Recency is tracked with a monotonic counter rather than a clock, so the eviction
order is a function of the call sequence alone. `eviction_candidate` reports what
would go next, which is what makes the policy testable from outside.

`peek` looks an entry up without counting the lookup or touching recency, for a
caller reporting on the cache rather than using it.

`CacheStats` counts hits, misses and evictions. Clearing the cache leaves the
statistics alone: they describe its history, and dropping the entries does not
undo the lookups that already happened.

## Sizing

The default capacity is 16384 entries. A capacity of zero is rejected rather
than treated as "disabled" — a cache that holds nothing but still counts
lookups is a confusing thing to have to reason about, and turning caching off is
better expressed by not consulting one.
