# Fitting the table-page weights

`PdfOptions.report_table_pages` names the pages that look like they hold a
table. `src/table_evidence.rs` finds the stretches of a page that could be
one and measures each; the weights that turn the measures into a verdict are
in `src/table_evidence/model.rs`, which `fit.py` writes. Nothing here runs in
the server.

Fit again after changing what is measured, or how:

1. **Pages with their tables marked by hand.** The committed weights come from
   DocLayNet v1.2 (CDLA-Permissive-1.0): 29,613 pages of its training and
   validation parts, tested on the 4,996 readable pages of its test part,
   which come from other documents. Any set will do that comes as PDFs with
   a box for each table; put it in the two tab-separated files the head of
   `fit.py` describes.
2. **What the server measures on them.**

   ```bash
   ls pages/*.pdf | cargo run --release --example table_evidence > measures.tsv
   ```

3. **The fit.** It prints, at several cuts, the share of pages with a table
   that are found and of pages without one that are named for nothing, and
   writes the weights together with a few answers the Rust side is tested
   against.

   ```bash
   python3 tools/table_pages/fit.py --train train/ --test test/
   cargo fmt && cargo test table
   ```

The cut favours finding tables: a page named for nothing costs a caller some
time, a page left out costs it the table.
