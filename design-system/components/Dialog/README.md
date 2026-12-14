# Dialog

A modal `<dialog>` for a single decision, such as installing an update.

Hand-written from `src/App.svelte` (restart dialog) and `src/lib/components/ExportModal.svelte`.

## Pairing

Center the eight characters below the QR and above the timer. Keep approval and decline actions in the same dialog after submission. Place the code copy icon beside the characters in both views. Separate groups of four with a dash. Use bold stat-sized characters in `nav-button-size` cells with `radius-md` corners. Place the read-only address and copy button below the manual code. The web app uses eight editable cells in the same two groups. Let cells shrink equally on narrow screens. Typing advances, deletion steps back and paste replaces all cells. For HTTP, offer a secondary button below the timer to switch between local hostname and IP without resetting the invitation. On expiry replace the invitation with danger text and offer Regenerate.

## Use
- `surface`, 1px `border`, `radius-xl`, `shadow-dialog`, padding 22px, max 400px. The export modal is wider (760px) with `radius-dialog`.
- Backdrop `#0009` (export modal: `rgba(0, 0, 0, 0.45)`).
- Title in `dialog-title`; body at line-height 1.5; actions right-aligned, secondary first, `primary` last.
- Copy: a question, then verbs on the buttons ("Later", "Restart and install"; "OK" for information).
