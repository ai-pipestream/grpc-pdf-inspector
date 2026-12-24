# Vendored: pdf-inspector 1.17.0

This directory is firecrawl's `pdf-inspector` crate, version **1.17.0**, copied
verbatim from crates.io (`~/.cargo/registry/src/index.crates.io-*/pdf-inspector-1.17.0`)
and then patched here. It is MIT licensed; `LICENSE` is the crate's own and is
unchanged. The firecrawl monorepo is AGPL and is not involved: this is the
published crate only.

## Why it is vendored

`docs/capture-deferrals.md` in the repo root carried four capture rows that were
blocked on nothing but visibility. Each one is data this crate already computes
and does not return, and each one was reachable only by an upstream change. The
crate's licence permits making that change here, so it is made here.

The private APIs, and what each unblocks:

1. **`include_invisible` and `skipped_invisible`** (`src/extractor/`,
   `src/extractor/content_stream.rs`). The content-stream walker recognises
   text drawn with rendering mode 3 and takes a parameter deciding whether to
   keep it, but every public entry point passed `false` and every caller
   discarded the `skipped_invisible` flag the walk returned. An OCR-under-image
   text layer or a hidden watermark could therefore not be emitted, and could
   not even be reported as having existed.
2. **The per-page text-quality analysis** (`src/text_quality.rs`).
   `analyze_text_quality`, its report and the letter-frequency correlation
   behind the garble verdict were all `pub(crate)`, so only the derived boolean
   escaped and `PageQuality.garble_score` had no source.
3. **The rect and line accessor** (`src/extractor/mod.rs`). `PdfRect` and
   `PdfLine` are public types, and so are the rect- and line-driven table
   detectors, but the memory-based accessor returning the geometry they run on
   was `pub(crate)`. Both detectors were therefore unreachable, so a table drawn
   with real rules was detected no better than a borderless one.
4. **The column detector** (`src/extractor/layout.rs`). `detect_columns` and
   `ColumnRegion` were `pub(crate)`, so layout complexity could not be
   recomputed from items a caller already holds, and FULL mode had to run a
   whole second read of the file to get the answer.
5. **The header, footer and folio stripper** (`src/markdown/mod.rs`).
   `strip_repeated_header_footer_lines` was `pub(crate)`, so a caller could not
   ask which lines the crate judges to be page furniture. The service renders
   one page at a time, and the classifier behind that function proves furniture
   by repetition across pages, so on the service's own calls it can prove
   nothing: the judgement had to be reachable over the whole document
   separately from the rendering, or be reinvented outside the parser.
6. **Form XObject placements** (`src/extractor/xobjects.rs`,
   `src/extractor/content_stream.rs`, `src/extractor/mod.rs`). The walker
   entered every Form XObject to read its text and knew, at the `Do`, the
   form's `/BBox` and the transformation in force, and reported neither. A
   figure included from another PDF is a form of paths with no image in it,
   so nothing said where it was drawn.
   `extract_text_with_positions_rects_and_forms_mem_with_invisible` returns a
   `PdfForm` per invocation beside the runs, rectangles and lines its sibling
   returns; the sibling entry points and the page walker's old name return
   exactly what they did.
7. **The OCR-layer fallback on the positioned runs** (`src/extractor/mod.rs`,
   `src/lib.rs`, `src/types.rs`). The region extractor adopts a scanned
   page's invisible OCR layer when the visible walk found no text, and the
   whole-document pipeline retries a mixed document the same way, but no
   entry point returning positioned runs did either.
   `extract_text_with_positions_rects_and_forms_mem_with_ocr_layer` applies
   the region extractor's own gate and thresholds (now shared as
   `has_visible_text` and `is_adoptable_ocr_layer`) page by page and returns
   an `OcrLayerExtraction` naming the pages whose runs are their layer.
8. **Detection's OCR recommendation** (`src/lib.rs`). `PdfTypeResult`
   carried `ocr_recommended` and `PdfProcessResult` dropped it;
   `PdfProcessResult.ocr_recommended` carries it.
9. **Which pages the walk turned** (`src/extractor/mod.rs`, `src/types.rs`).
   A page whose text is drawn at 90 degrees has its runs, rectangles and
   lines swapped into a landscape frame with no translation, so their y
   values are negative. The walk knew which pages it swapped and kept it to
   itself. `OcrLayerExtraction.rotated_pages` names them, so the service can
   move what it emits onto the page a reader sees.
10. **Each run's hull** (`src/types.rs`, `src/extractor/content_stream.rs`,
    `src/extractor/xobjects.rs`, `src/extractor/mod.rs`). A run's `x`, `y`,
    `width` and `height` are its origin and its extents along the device
    axes, which for text drawn turned, mirrored or skewed is a zero-width
    line, and which the rotated-page correction moves into a frame of the
    crate's own. The combined matrix the walker had at the show operator
    was thrown away. `TextItem.hull` is the axis-aligned box of the glyph
    frame in user space, from that matrix, kept out of the correction's
    way; image placements carry theirs the same way, merged runs the
    union of their parts, and link annotations and form fields their
    rectangle. A TJ segment's hull covers the furthest the pen went either
    way inside it. No hull is measured where the model is not followed in
    full: a font with no widths, a vertical font (a `-V` CMap name, an
    embedded CMap stream saying `/WMode 1` in its dictionary or its body).
11. **Each page's boxes and rotation** (`src/types.rs`,
    `src/extractor/mod.rs`). The walk had the page dictionary open and
    read neither its boxes nor its `/Rotate`.
    `OcrLayerExtraction.page_boxes` is a `PageBox` per walked page, so a
    caller placing the runs on the displayed page needs no second read of
    the file.
12. **Which way a turned page's text reads** (`src/extractor/content_stream.rs`,
    `src/extractor/mod.rs`, `src/types.rs`). The rotation vote saw every
    show operator's combined matrix and counted only whether it was
    sideways. Text reading down the sheet (`[0, -b, b, 0]`) runs towards
    smaller x in the landscape frame and text reading up (`[0, b, -b, 0]`)
    towards larger x, so a caller cutting a grid's bands in that frame
    needs to know which. The vote now also counts the downward operators,
    and `OcrLayerExtraction.downward_pages` names the rotated pages whose
    text mostly reads down. The frame itself is unchanged.

13. **Why detection recommends OCR** (`src/detector.rs`, `src/lib.rs`).
    `ocr_recommended` came from several branches with different reasons
    behind it (scanned pages beside text, a scan's OCR layer, text over a
    page-sized image, a dense newspaper layout), and only the bit escaped.
    `PdfTypeResult.ocr_recommendation_reasons` and
    `PdfProcessResult.ocr_recommendation_reasons` carry an
    `OcrRecommendationReason` list beside it, so a caller can tell a
    recommendation about the named pages from one about the whole
    document.
14. **Which characters of the markdown are the page's own**
    (`src/markdown/literal.rs`, `src/markdown/convert.rs`, `src/types.rs`,
    `src/markdown/mod.rs`). The renderer copies page text into its output
    unescaped, so an asterisk, a `#`, a backtick or a `<` that the page
    drew is indistinguishable in the string from the markup the renderer
    writes, and only the renderer knows which is which.
    `to_marked_markdown_from_items_with_rects_and_page_count` returns the
    same string as its unmarked sibling beside the byte offset of every
    such character that is page text. Inside, those characters travel
    through the cleanup passes as Unicode noncharacters and are put back
    at the end; `MarkdownOptions.mark_literals` turns that on and no other
    entry point sets it. The one pass that read a drawn `<` as text, the
    URL matcher, treats its stand-in the same way.

## Patches that change what the crate does

Some patches go further than visibility, because the service could not be
made safe or correct from outside the crate. Each is written up with its
reasons in `docs/capture-deferrals.md`.

- **The whole-document pipeline says why it returned no text**
  (`src/lib.rs`). `process_document` returned `markdown: None` and `Ok` when
  extraction failed on a mixed document (`.ok()` dropped the error), when a
  mixed document's garbage text reclassified it as scanned, when a text
  document's text was garbage, and when every page used glyph-id fonts. The
  result now carries `text_withheld: Option<TextWithheld>` naming which, with
  the extraction error kept in `ExtractionFailed`.
- **Symbol soup is garbled text** (`src/text_quality.rs`). A page whose
  characters are mostly rare ASCII symbols (glyph codes passed through by a
  font with no ToUnicode CMap) is SUSPECTED_GARBLED, which the letter
  statistics could not say because such a page has almost no letters.
- **Detection follows the text rendering mode** (`src/detector.rs`). The
  byte scanner counted every show operator as text, including the hundreds
  of invisible (Tr 3) ones behind a searchable scan's page image, so such a
  scan classified text-based with no OCR pages. Invisible show operators
  are now counted apart, an image page whose text is all invisible is a
  scan carrying an OCR layer (and its document is Mixed), and the per-page
  OCR list is built for text-based documents too, not only mixed ones.
  Detection and extraction both keep the mode as graphics state: `BT` no
  longer resets it, only `Tr` and `Q` change it.
- **A leading TJ displacement moves the run** (`src/extractor/content_stream.rs`,
  `src/extractor/xobjects.rs`). A number at the head of a TJ array, or
  right after a segment flush, moves the pen before the next segment's
  first glyph. The walker added it to the running width but left the
  segment's origin at the old pen position, so `[12719(31)]TJ` reported
  "31" twelve ems right of where it is drawn, with a width that included
  the jump. The origin now follows the pen while the segment is empty.
- **Runs drawn wholly off the page are dropped** (`src/extractor/mod.rs`).
  The neighbouring-page clip kept short fragments outside the crop box
  because their coordinates could not be trusted. With the hull measured
  from the full matrix they can be: a run, image or form placement whose
  hull lies entirely outside the visible box (the crop box cut to the
  media box, the media box when they do not meet or there is no crop box),
  past the clip's six points of grace, is dropped before the markdown is
  rendered. A run with no hull is never dropped, nor is one continuing an
  on-page line pen to pen on the same baseline. A page whose runs are an
  adopted OCR layer is left alone.
  Every text run and image either clip drops is counted per page on
  `OcrLayerExtraction.off_page_runs`, so a caller can say the page carried
  more than came back; it used to be a debug log.
- **Horizontal scaling is applied** (`src/extractor/content_stream.rs`,
  `src/extractor/xobjects.rs`). `Tz` was never read, so a run set at 50 Tz
  advanced twice as far as drawn and every TJ offset after it landed twice
  as far off. The factor now scales every glyph advance, the Tc and Tw
  spacing and every TJ offset, in both walkers, and is saved and restored
  with q and Q. A Form XObject starts in its caller's Tz, Tc and Tw, as
  the graphics state it runs in says.
- **A scanned verdict reads every page** (`src/detector.rs`, `src/lib.rs`).
  Detection samples eight pages, and a text or mixed verdict is checked
  page by page afterwards, but a scanned one was given from the sample
  alone: it listed every page for OCR and turned extraction off, so a
  born-digital page outside the sample lost its text layer. When the
  sample finds no text page, every other page is now read before the
  verdict, so a text page anywhere makes the document `Mixed`.
  `PdfProcessResult` carries detection's `pages_sampled` and
  `pages_with_text`.
- **An object stream past the limit is refused, not skipped**
  (`src/guard.rs`, `src/lib.rs`). lopdf 0.44 steps over an object stream
  that would inflate past `max_decompressed_size` and drops every object
  packed in it, with no error, while a content stream past the same
  ceiling interrupts the run. After a load, a cross-reference entry that
  places an object in an object stream with that object missing sends the
  file through a second load that keeps object streams undecoded; a stream
  that lost objects and decodes past the ceiling then fails the load with
  `Interrupt::DecompressionLimit`. One that fails to decode for another
  reason is left to lopdf's repair, and one no entry points into loses
  nothing and is not reported.
- **Decoding is bounded** (`src/guard.rs`, and every decoding call site).
  Every stream the crate decodes goes through the guard module, which holds
  it to a per-stream ceiling and a per-run budget, loads documents with the
  ceiling as lopdf's `max_decompressed_size`, and lets a caller's
  `ParseGuard` stop a run at a deadline or on cancellation at page
  boundaries. `PdfError` gained an `Interrupted` variant for it, which is
  the one change to a public type's shape.

- **The page tree is walked without trusting its `/Count`**
  (`src/page_tree.rs`, and every former `Document::get_pages` call site).
  lopdf's page iterator reports the `/Count` of the `/Pages` nodes still
  ahead of it as its size hint, and `get_pages` collects through a `Vec`
  that reserves the hint before it has seen a second page. An empty inner
  node claiming 2^40 descendants aborted the process with a failed
  allocation of terabytes, and one claiming 2^60 panicked on capacity
  overflow. `page_tree::pages` finds the same pages in the same order,
  inserted one at a time.
- **Zero-width format characters are kept** (`src/text_utils.rs`,
  `src/extractor/content_stream.rs`, `src/extractor/xobjects.rs`). U+200B,
  ZWNJ, ZWJ and the word joiner are source characters and pass through
  `expand_ligatures`, and a kerning gap next to one does not become a word
  space. The soft hyphen and the byte-order mark are still removed.
- **A page nobody could read is not a scan** (`src/detector.rs`,
  `src/guard.rs`, `src/lib.rs`, a direct `flate2` dependency). Detection
  counted a page whose `/Contents` was missing, not a stream, or would not
  decode exactly like a page with nothing drawn on it, and zero text
  operators fell through to `Scanned` at 0.9. A document whose page tree
  reaches no page is now `PdfError::Parse`, and so is one none of whose
  pages could be read (the sample is widened to every page before giving
  up). A page with missing or damaged content is left out of the
  classification counts, always lands in `pages_needing_ocr`, and carries
  the new reason `OCR_REASON_UNREADABLE_CONTENT` ahead of any other. To see
  damage lopdf hides (it returns whatever inflated before a corrupt Flate
  stream as if it were the whole), `guard::inflate_checked` re-runs a
  `FlateDecode` stream through `flate2` and reports invalid data, or data
  that ends with more than a checksum's worth of bytes after it. A missing
  end marker or a wrong checksum alone is not reported: real writers
  produce both and every reader accepts them.

- **A walk that stops short says so** (`src/types.rs`,
  `src/extractor/xobjects.rs`, `src/extractor/content_stream.rs`,
  `src/extractor/content_decode.rs`, `src/extractor/mod.rs`). A page
  whose content stream passes the operator cap, a page whose forms pass
  the per-page budget or the depth cap, a `Do` of an XObject entry that
  names no readable stream, and a content stream lopdf stops parsing at a
  stray token with operators after it were each walked partway or not at
  all, with at most a `log::warn!`. The walk now records each as a
  `WalkTruncation` in the page's `FormWalkBudget`, and
  `OcrLayerExtraction.truncated_pages` carries them per page.
  `decode_content_bounded` parses strictly first and, only when that
  fails, leniently, counting operators to tell lost operators from
  trailing junk.

- **The gid-glyph verdict follows the fonts a page uses, and reaches the
  OCR-layer entry point** (`src/extractor/fonts.rs`,
  `src/extractor/content_stream.rs`, `src/extractor/xobjects.rs`,
  `src/extractor/mod.rs`, `src/types.rs`). A page was "gid-encoded" when
  any font in its resources named glyphs `/gidNNNNN` without a ToUnicode
  CMap for them, so a resource dictionary shared across pages convicted
  every page, and text such a font drew inside a Form XObject convicted
  none. `build_font_encodings` now names the fonts, and the walk sets the
  flag when a show operator in one of them adds a run, on the page or in
  any form it invokes. `extract_text_with_positions_rects_and_forms_mem_with_ocr_layer`
  dropped the verdict; `OcrLayerExtraction.gid_encoded_pages` carries it.
- **Forms inside forms need no deeper stack** (`src/xobject_walk.rs`,
  `src/detector.rs`, `src/tounicode.rs`). A form can draw a form that draws
  a form. The three functions that go through them, for the text and the
  images detection counts and for the fonts with a ToUnicode CMap, called
  themselves for each, and some five thousand forms ran a thread with two
  megabytes of stack out of it, which ends the process and not the call.
  They keep their place in a list now, and meet the same streams in the
  same order.
- **What a page inherits is found without a deeper stack** (`src/page_tree.rs`
  and, outside the tests, every former `Document::get_page_resources` and
  `get_page_fonts` call site). lopdf 0.44 goes up from a page with a function
  that calls itself for every node above it, which some ten thousand nodes
  turn into the same end. `page_tree::page_resources` and
  `page_tree::page_fonts` go up in a loop, with the same answers.

- **The column detector looks at each run once** (`src/extractor/gutters.rs`,
  `src/extractor/layout.rs`). It went through every run of the page again
  for every gap it found between them, four times over, and a page can be
  drawn to have about as many gaps as runs: one of 1,500 columns took 17
  seconds before a line of it was rendered. What lies left and right of all
  the gaps is now added up in one pass, and so is how much lies over each
  bin of the histogram. The columns found are the same.

- **The bars of a chart are looked for once per breadth**
  (`src/tables/detect_rects/bars.rs`, out of `src/tables/detect_rects.rs`).
  Whether a cluster of rectangles is a bar chart was asked of every rectangle
  in it, each time against all the others, and the cells of a large sheet are
  such a cluster: one of 300 rows and 300 columns took twenty seconds. The
  rectangles of one breadth are gone through once now, and a cluster that
  needs more than four million looks is taken for no chart. That is 25 times
  what any cluster on 35,000 real pages needed, and the answers there are the
  same.
- **Shaded rows are not a table of their own**
  (`src/tables/detect_rects/highlight.rs`, `src/tables/detect_rects.rs`,
  `src/markdown/mod.rs`). A table that shades some of its rows often draws a
  rectangle behind each of their cells. Those are a grid, so the shaded rows
  came out as a small table, and the table around them lost them. Rectangles
  make no table now, and are no hint where to look for one, when the text goes
  on outside of them in the same columns: at least three of them, for at
  least three rows and half as many as the rectangles have. A page is not cut
  into two halves through such a table either. The renderer hands over the text
  of all pages at once, and only the rows of the table's own page count.
- **Rectangles of one cluster are not compared again**
  (`src/tables/detect_rects.rs`). Clusters are found by comparing the
  rectangles that share a square of the page, pair by pair, so a stack of
  large ones was compared again in every square it covers. That took up to 45
  milliseconds, and the clusters of a page are asked for several times. A
  square whose rectangles are in one cluster already is passed over now. The
  clusters are the same.

- **A grid that lines of text go across is no table**
  (`src/tables/detect_rects/crossed.rs`,
  `src/tables/detect_rects/highlight.rs`). Boxes around paragraphs, a frame
  in a frame and the bands of colour behind a page make a grid as well, and
  the text in it came out in pieces, or a whole page in one cell. Rectangles
  make no table now when three lines, one under the other, go across the
  middles of the same two columns and leave no gap between them that all three
  have. The words of a heading over several columns are one line or two, and
  short cells that stand as close as words leave the same gap in every row.
  A cell of three lines over several columns looks the same as a paragraph, so
  its table is left out as well.
- **Tables of data can be left out** (`src/markdown/mod.rs`).
  `MarkdownOptions` has a field `data_tables`, on by default. Without it only
  a table of contents is a table to the renderer, and text that stands in rows
  and columns stays text. The eight places that took a table out of the text
  are one now, `TableDetectionOutput::record`.
- **Rectangles can be kept to the tables** (`src/markdown/mod.rs`). They do
  more in the renderer than draw tables: six of them anywhere on a page are a
  sign that text in columns is no table, a cluster of them can pass for a
  chart, whose text is kept out of tables, sixty can cut the page in two, and
  the bars of a chart can pass for the days of a calendar, one column for each
  edge. `MarkdownOptions` has a field `rects_only_for_tables`, off by default.
  With it they are looked at for the tables they draw, and to keep a page from
  being cut in two through a table that they draw a part of.
- **A table says where its lines are** (`src/tables/table.rs`,
  `src/tables/detect_rects/cell_lines.rs`, `src/tables/detect_rects.rs`,
  `src/tables/detect_lines.rs`). `Table.columns` and `Table.rows` are the
  middles of the cells, the sides of them or the places of their text, one way
  in each detector, so nobody could tell where a cell is. `Table` has a field
  `edges` with the lines on both sides of every column and row, wherever boxes
  or rules show them. Where the boxes show the rows alone, a line between two
  columns is in the middle of the room their text leaves. `Table` moved into a
  file of its own.
- **A table is looked for once where its columns are boxed**
  (`src/tables/detect_rects.rs`, `src/markdown/mod.rs`). Rectangles that make
  no table are a hint where to look for one, and the renderer looked at each
  hint by itself. The columns of a table that are drawn as a box each name the
  same rows, so it found the same table once for every column. Hints that share
  rows are one place now.
- **The row of a run is looked up** (`src/markdown/baselines.rs`,
  `src/tables/grid.rs`). Whether a cut between two columns goes through a table
  was asked by comparing each run with every row found so far, and each row
  with every run of the page. The rows of a table without boxes were gone
  through for every run as well. On a page of 100,000 boxes and on one of 8,000
  rows half of the time went there. The answers are the same.

## How the patches are kept auditable

The copy landed in its own commit, with the tree building and testing
identically to the registry build, before any API was touched. Each patch is a
separate commit after it, listed by SHA in `docs/capture-deferrals.md`. The
visibility patches are additive: nothing that was public changed shape. The
patches under "Patches that change what the crate does" are the
exceptions, with their reasons there, and they bring their own tests beside
the ones the crate shipped with. One more exception is listed there under
"Vendored dependency moves": the lopdf dependency moved ahead of upstream at
the owner's request, with the one call site the API change reached.

The crate's unit tests run in CI on its own manifest and lock. The upstream
tests that read `tests/fixtures` are marked `#[ignore]`, since the published
crate does not ship that directory.

The crate keeps its own style, its own formatting and its own lint posture.
Files here are not reformatted to match the service.

## Re-vendoring a newer release

Copy the new version over this directory, keep this README and re-apply the
patches by reading the commits named in `docs/capture-deferrals.md`. Do not
merge the service's style into the crate.
