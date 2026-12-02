@Olima34, a question for a maintainer about #648 (keeping the mirror-cache snapshots a pool-table change cannot have touched), and what has been checked since my last comment.

**The question: may `BAREMETAL_MIRROR_CACHE_KEEP` be an exception to "the number of switches must not rise"?** @debug30157's review points out that it takes the registry from 292 to 293 and that the rule has no exception for experiments. It is an experiment row: off by default, owner this issue, expiring 2026-12-15, after which it is deleted with the path or the path becomes the behaviour. I put it behind a switch because that was the term set for this task (any fix behind a new switch, off by default) and because of the one assumption below. If the answer is no, tell me which you prefer: I retire a named row in the same PR (I would rather not pick someone else's switch myself), or the PR waits for the bench evidence and lands with no switch.

#648 is back to draft: it stays one until three `bench.sh` runs a side exist, which this Mac cannot give yet (no saved scene profile; my runs start from the intro by hand).

**Checked since: does a kept snapshot ever differ from what a decode would give?** The switch rests on one assumption: a texture's registration changes whenever what its entry must show changes. On my working branch (not in the PR: it hooks into `native/host.rs`), with the switch on, every replay of a snapshot that had been kept across a pool-table change was followed by a decode of the same record into the same entry, and the two were compared: the words the GPU reads, the stamp, the followed range, the span, typed, image and twin notes. One attended run on the M5 Air, 2,432 frames from launch through the world's load, the prologue cell and a walk out and back:

| | Texture views | Typed buffer views | Differed |
| --- | ---: | ---: | ---: |
| Whole run | 828,023 | 425,916 | 0 |
| Of that, the walk (512 frames) | 504,947 | 258,605 | 0 |

A unit test shows the check finds a texture swapped with no new registration. By reading, every input of a texture view's decode changes through `register_texture`, `register_depth`, `set_dropped_levels`, the making of a twin, or a release (eviction and cover included), each of which bumps the resource's version or drops its snapshots at once; #648 now has a test that walks those with a pool-table change between each.

Limits: this is the opening scene, not travel through the world (4 fps here); no pool was released in any run; the picture looked right to me.

**The frame time is not established.** Walking the same route, one run a side: 265 ms a frame with the switch off, 270 ms on (medians), off before on with the Mac warming, so it shows nothing either way. The decodes do fall (3,744 to 2,584 a frame; a texture decode 3.5 to 0.55 us). The 6 % in my last comment is two runs a side, standing still, with tracing on. So the claim today is "fewer and cheaper decodes, checked for correctness", not a frame rate.

**The plain buffer views (the largest piece left), split in the game:** 261 to 269 ns each, in four near-equal parts: resolving the pool mapping about 25 %, dropping the old notes and writing the address, stride and range notes 28 %, the Metal entry write 27 %, the stamp 20 %. Nothing in it stands out, and 6 to 7 % of them name a buffer object. Every part costs 2.5 to 7 times what it does in a Rosetta benchmark with warm memory, as do replays and the compare. I have no change to propose there yet.
