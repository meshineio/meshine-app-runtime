# Services · v0.1 draft

A service exposes observable properties, callable methods and transient
events. Generate versioned descriptions from registered APIs where possible.
Include types, ranges, units and writability. A manifest requests access.
Only the host supplies approved capabilities. Local and mock providers can
implement the same contract.

## Example write sequence

1. A slider reads volume 20 at revision 4.
2. The user drags to 35 and then 80. Display 80 while the write of 35
   is pending. Keep only the latest queued value for this slider.
3. When 35 is acknowledged at revision 5, send 80. Keep displaying 80.
4. If the provider rejects 80, show the latest confirmed value and error.
   Ignore older revisions. A successful acknowledgement must identify
   the resulting revision so delayed snapshots cannot undo the edit.

Expose the value as audio.volume. Proposed metadata helpers include
status(audio.volume) and error(audio.volume). On disconnect mark data stale,
discard pending edits and resubscribe for a fresh snapshot on reconnect.
Verify revision support in Meshine before committing to these semantics.

Methods have request IDs, arguments and success or failure results.
Never replay calls automatically on reconnect. For a paged directory
listing, ignore late results after navigation. Decide how screens declare
result handling by prototyping that example.
