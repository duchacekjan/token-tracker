# ExportModal

The CSV export dialog: choose sessions, models, projects, level, fields and format, then save.

Hand-written from `src/lib/components/ExportModal.svelte`. Field names are illustrative; the real list comes from `src/lib/export/fields.ts`.

## Use
- Native `<dialog>` opened modal: `surface`, 1px `border`, `radius-dialog`, up to 760px wide and 90vh tall; backdrop `rgba(0, 0, 0, 0.45)`; a click on the backdrop closes it.
- Header 16px with a `border` rule; body scrolls; footer has the status left, then Cancel and the `primary` Export.
- Group options in `fieldset`s (`radius-lg`, 12px `muted` legends). Bulk actions in a legend are `button.link` (`accent`, 12px): All, None, Defaults.
- Starts from the Data page's current filters.
- Status line: "{n} sessions", "{n} transcripts" or "~{n} turns"; while working "Loading turns {i}/{n}…", "Building CSV…"; errors in `danger`.
- A semicolon delimiter defaults to a comma decimal and a UTF-8 BOM. When decimal equals delimiter, show the `warn` note.
- An invalid "Min cost USD" sets `aria-invalid` and a `danger` border; Export stays disabled until something is selected.
