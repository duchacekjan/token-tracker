# Dialog

A modal `<dialog>` for a single decision, such as installing an update.

Hand-written from `src/App.svelte` (restart dialog) and `src/lib/components/ExportModal.svelte`.

## Use
- `surface`, 1px `border`, `radius-xl`, `shadow-dialog`, padding 22px, max 400px. The export modal is wider (760px) with `radius-dialog`.
- Backdrop `#0009` (export modal: `rgba(0, 0, 0, 0.45)`).
- Title in `dialog-title`; body at line-height 1.5; actions right-aligned, secondary first, `primary` last.
- Copy: a question, then verbs on the buttons ("Later", "Restart and install"; "OK" for information).
