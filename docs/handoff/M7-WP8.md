---
wp: M7-WP8
pr: 113
date: 2026-12-09
---
Finished documentation is out of the tree: the M0–M6 roadmap sections with their 146 handoff fragments, and 42 design proposals, UX reviews, plans, audits and records; all of it is under the tag `archive/docs-2026-12-09`.
Contract: closing a milestone means tagging the commit and deleting its roadmap rows and fragments in one PR (`docs/handoff/README.md`); the generator accepts an empty fragment set and then leaves the date stamp alone.
Read an archived file with `git show archive/docs-2026-12-09:<path>`; no live file links into the removed paths.
Not verified: nothing on a device; the open items lifted into M7 were taken from the archived audits and only spot-checked against the code.
Easy to get wrong: a fragment whose roadmap row is gone makes the generator treat its milestone as open and print it in full, so remove rows and fragments together.
