# How tables are found

`src/table_finder.rs` finds the tables of a page. It reads what the page shows:
its texts with the place of each letter, the lines and boxes it draws, and the
regions where its caller has seen signs of a table. It knows nothing of PDF, and
nothing in the service calls it yet.

A table comes from one of three places.

1. **Lines and boxes that the page draws** (`drawn.rs`). They cut an area into
   cells. A page often rules only the names, every fifth row or nothing but the
   outside, so the rows and columns that the lines leave out come from the texts
   in between (`refine.rs`, `bands.rs`). Names and first rows that stand above
   the lines are added (`above.rs`, `drawn_names.rs`).
2. **A caption with rules under it** (`captions.rs`). `Table 3` says that a
   table is there, and its first and last rule say where it ends. The caption of
   a figure says the opposite, and the rules of a program are none of a table.
3. **Texts that stand in columns** (`blocks.rs`, `by_text.rs`). The lines around
   a region are cut into blocks, and the lines with values say where the columns
   are: what no value goes over is the space between two of them. A page that is
   set in columns is read one column at a time (`page_columns.rs`).

Then the pieces of one table are joined, and tables in one grid are parted
(`join.rs`). `judge.rs` turns down what only looks like a table: the frame of a
page, boxes behind words, diagrams, charts, lists and forms.

## What a table says

- **Rows, columns and cells.** Every cell has its text, and the rows and columns
  it is over.
- **Boundaries.** A grid has the lines between and around its columns, and those
  between and around its rows. They are the lines that the page draws, and the
  middle of the space between the texts where it draws none.
- **Names.** `Grid::names` counts the rows at the top that name what is below
  them (`header_rows.rs`). It is 0 when the first row holds values like all
  others. A name can be over several columns (`names.rs`): those that the line
  under it goes over or, without a line, those around its middle. Many files
  draw that line in pieces. Those that touch are one line, and under one name
  alone all of it is that name's. Where several names stand over it, each has
  the piece that is the edge of its own cell. A line that begins with the first
  column is over that one too when the name is in its middle. A name further
  right leaves the first column to a name of its own. A text alone above a line
  under all of the table is its title in the middle of the table, at its right
  end or over the first column. Anywhere else it is a name over all values. A
  label can be beside a group of rows (`labels.rs`).

## How long a page may take

Most steps go over the texts and lines of a page a few times. Some look at one
of them for each of another, and on a page made to be slow those looks multiply.
They are counted (`looks.rs`): up to 30 million to find the tables that the page
draws, and as many again for those without lines. A page that needs more for the
second is left with the tables it draws, which may take as many once more to
finish. One that needs more for the first has none. `Tables::is_crowded` says so
in both cases. The busiest of some 36,000 real pages needs 4.6 million.

## Tests

The unit tests of each module are made by hand (`made.rs` sets the texts).
`src/table_finder/tests/pages.txt` holds 26 real pages. They are cut down to the
lines that matter, their words are replaced by others of the same length, and
under each page stand its tables as they have to come out. `tests/any.rs` makes
3,000 random pages and checks what holds for all of them: each place of a table
has one cell, and no word is in two of them.

## What it gets wrong

- A chart with many bars and a scale beside them can pass for a table, and so
  can some diagrams, formulas and programs.
- Rows of words in one drawn box, without a line or a wide space between them,
  are one cell.
- Two tables that stand side by side can be one: in one frame, or when each has
  a caption and their lines are 4 points apart or less.
- A column with nothing but `*` in it is read as marks of the numbers before it,
  also where the sign stands for a value that is missing.
- How near two lines have to be to be one is told in points. On a page whose
  letters are smaller than about 2 points two of its lines can be read as one.
