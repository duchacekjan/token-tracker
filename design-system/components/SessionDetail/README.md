# SessionDetail

The page for one session: usage cards, identity fields, then its transcripts and turns.

Hand-written from `src/lib/components/SessionDetail.svelte`; the Turns table below it follows SessionTable.

## Use
- Toolbar: "← Back", the project name in bold, the harness badge with its 12px icon.
- Cards in order: Input, Output, Cache write, Cache read, Reasoning, Total tokens, Cost, Turns (integers via en-US grouping); Started and "Ended · Duration" as `wide`; Models, then Session id (`mono`) and Project in `identity-fields`, then File (`mono`) as `full`.
- Unpriced models: a `badge warn` "unpriced: {models}"; a cost card with them gets the title "No price for {models}".
- Transcripts table: Main first, then workers labelled by agent and typed with a `tag`; cost with a `badge warn` "partial" when some models lack prices; Share in percent to one decimal.
- A removed log shows `badge muted-badge` "log deleted" titled "Original log file was removed; data kept in local database".
- Turns: a `section-head` with a transcript filter select ("All transcripts"); states "Loading turns…", "No turns recorded.", "Failed to load session: {error}".
