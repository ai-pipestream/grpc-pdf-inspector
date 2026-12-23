# SPDX-License-Identifier: Apache-2.0
"""Fit the weights that decide whether a page holds a table.

Reads the measures `cargo run --example table_evidence` prints and the tables
people marked on the same pages, fits boosted trees to them, reports how the
fit does on pages it never saw, and writes `src/table_evidence/model.rs`.

    python3 tools/table_pages/fit.py --train DIR --test DIR [--also NAME=DIR ...]

Each DIR holds three tab-separated files:

    measures.tsv  what the example printed
    pages.tsv     file, page, doc
                  one line per page: where it is, and the document it was
                  taken from
    tables.tsv    file, page, left, bottom, right, top
                  one line per table, its box in shares of the page

Needs numpy, pandas and scikit-learn.
"""

import argparse
from pathlib import Path

import numpy as np
import pandas as pd
from sklearn.ensemble import HistGradientBoostingClassifier

OUT = Path(__file__).resolve().parents[2] / "src/table_evidence/model.rs"
BOX = ["left", "bottom", "right", "top"]
# A page is said to hold a table when a candidate's weight reaches this.
CUT = 0.2
TREES, LEAVES, RATE = 150, 15, 0.1


def measures(lines: pd.DataFrame) -> list[str]:
    columns = list(lines.columns)
    return columns[columns.index("top") + 1 : columns.index("id")]


def read(folder: Path):
    """The pages, with whether each holds a table, their candidates, and the
    boxes of the tables on each page."""

    def table(name: str) -> pd.DataFrame:
        lines = pd.read_csv(folder / name, sep="\t", dtype={"file": str, "doc": str})
        return lines.assign(id=lines.file + "#" + lines.page.astype(str))

    lines, pages, marked = table("measures.tsv"), table("pages.tsv"), table("tables.tsv")
    # The measures are 32-bit where they are weighed, so they are here: a
    # split between 0.8 and its neighbour must fall on the same side.
    lines = lines.astype(dict.fromkeys(measures(lines), np.float32))
    # A page the parser could not read has no measures, and is no example.
    pages = pages[pages.id.isin(lines.id)].reset_index(drop=True)
    pages["table"] = pages.id.isin(marked.id)
    found = lines[lines.what == "candidate"].merge(pages[["id", "doc"]], on="id")
    return pages, found, {i: g[BOX].to_numpy() for i, g in marked.groupby("id")}


def label(found: pd.DataFrame, tables: dict) -> pd.DataFrame:
    """Say which candidates are tables, and leave out the doubtful ones.

    A candidate is one when most of it lies in marked tables and it covers a
    fair part of one: a header row alone is not. One that only brushes a
    table says nothing either way.
    """
    inside, covers = np.zeros(len(found)), np.zeros(len(found))
    for at, (page, *box) in enumerate(found[["id", *BOX]].itertuples(index=False)):
        marked = tables.get(page)
        if marked is None:
            continue
        across = np.minimum(box[2], marked[:, 2]) - np.maximum(box[0], marked[:, 0])
        up = np.minimum(box[3], marked[:, 3]) - np.maximum(box[1], marked[:, 1])
        shared = across.clip(0) * up.clip(0)
        inside[at] = shared.sum() / max((box[2] - box[0]) * (box[3] - box[1]), 1e-6)
        area = (marked[:, 2] - marked[:, 0]) * (marked[:, 3] - marked[:, 1])
        covers[at] = (shared / area.clip(1e-6)).max()
    found = found.assign(table=(inside >= 0.5) & (covers >= 0.2))
    return found[found.table | (inside < 0.2)]


def fit(found: pd.DataFrame, names: list[str]) -> HistGradientBoostingClassifier:
    # A long document's pages look alike, so its candidates count for less.
    weight = 1 / np.sqrt(found.groupby("doc").doc.transform("size"))
    model = HistGradientBoostingClassifier(
        max_iter=TREES,
        learning_rate=RATE,
        max_leaf_nodes=LEAVES,
        l2_regularization=5.0,
        min_samples_leaf=60,
        early_stopping=False,
    )
    return model.fit(found[names], found.table, sample_weight=weight)


def report(name: str, pages: pd.DataFrame, found: pd.DataFrame, weights) -> None:
    """At each cut, the share of pages named out of those that hold a table
    and out of those that do not."""
    best = pd.Series(weights, index=found.id).groupby(level=0).max()
    best = pages.id.map(best).fillna(0).to_numpy()
    held = pages.table.to_numpy()
    print(f"{name}: {len(pages)} pages, {held.sum()} with a table")
    for cut in (0.1, 0.15, CUT, 0.25, 0.3, 0.4):
        named = " ".join(
            f"{(best[side] >= cut).mean():.3f} {what}"
            for side, what in ((held, "found"), (~held, "for nothing"))
            if side.any()
        )
        print(f"  cut {cut}: {named}", flush=True)


def rust(model: HistGradientBoostingClassifier, names: list[str], checks: pd.DataFrame) -> str:
    """The fitted trees as typed constants."""

    def number(value: float) -> str:
        text = np.format_float_positional(np.float32(value), unique=True, trim="0")
        return text

    def split_at(value: float) -> str:
        # Measures are 32-bit. The threshold rounded down keeps every one of
        # them on the side the fit put it.
        at = np.float32(value)
        return number(np.nextafter(at, np.float32(-np.inf)) if at > value else at)

    trees = []
    for (tree,) in model._predictors:
        nodes, order = tree.nodes, []

        def walk(at: int) -> int:
            place = len(order)
            order.append(None)
            node = nodes[at]
            if node["is_leaf"]:
                order[place] = f"L({number(node['value'])})"
                return place
            walk(node["left"])
            high = walk(node["right"])
            measure = names[node["feature_idx"]]
            order[place] = f"S({measure}, {split_at(node['num_threshold'])}, {high})"
            return place

        walk(0)
        trees.append("    &[" + ", ".join(order) + "],")
    base = number(model._baseline_prediction.item())
    cut = number(np.log(CUT / (1 - CUT)))
    raw = model.decision_function(checks[names])
    answers = [
        "        ([" + ", ".join(number(v) for v in row) + f"], {number(weight)}),"
        for row, weight in zip(checks[names].to_numpy(), raw)
    ]
    return TEMPLATE.format(
        base=base,
        cut=cut,
        count=len(trees),
        trees="\n".join(trees),
        checks=len(answers),
        answers="\n".join(answers),
    )


TEMPLATE = """\
// SPDX-License-Identifier: Apache-2.0

//! The weights of [`super::Candidate::is_table`]: boosted trees, written by
//! `tools/table_pages/fit.py`. Do not edit; fit again.

#![allow(clippy::approx_constant, clippy::unreadable_literal)]

use super::Measure::{{self, *}};
use super::Measures;
use Node::{{Leaf as L, Split as S}};

/// One node of a tree.
#[derive(Clone, Copy)]
enum Node {{
    /// What this tree adds.
    Leaf(f32),
    /// The next node when the measure is at most the number, else the node
    /// at the index.
    Split(Measure, f32, u8),
}}

/// The weight from which a candidate is a table.
pub(super) const CUT: f32 = {cut};

/// The weight of a candidate before any tree is asked.
const BASE: f32 = {base};

/// Weigh one candidate's measures together.
pub(super) fn weigh(measures: &Measures) -> f32 {{
    TREES.iter().fold(BASE, |sum, tree| {{
        let mut at = 0;
        loop {{
            match tree[at] {{
                L(adds) => return sum + adds,
                S(measure, most, _) if measures[measure as usize] <= most => at += 1,
                S(_, _, high) => at = usize::from(high),
            }}
        }}
    }})
}}

#[rustfmt::skip]
static TREES: [&[Node]; {count}] = [
{trees}
];

#[cfg(test)]
mod tests {{
    use super::*;

    /// Candidates the fit was not shown, with the weight it gives each.
    #[rustfmt::skip]
    static ANSWERS: [(Measures, f32); {checks}] = [
{answers}
    ];

    #[test]
    fn weighs_as_the_fit_does() {{
        for (measures, expected) in &ANSWERS {{
            let weight = weigh(measures);
            assert!(
                (weight - expected).abs() < 1e-3,
                "{{weight}} is not {{expected}} for {{measures:?}}"
            );
        }}
    }}
}}
"""


def main() -> None:
    args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    args.add_argument("--train", type=Path, required=True)
    args.add_argument("--test", type=Path, required=True)
    args.add_argument("--also", action="append", default=[], metavar="NAME=DIR")
    args = args.parse_args()

    pages, found, tables = read(args.train)
    test_pages, test_found, _ = read(args.test)
    # Pages of a document the test has are not trained on.
    shared = set(test_pages.doc)
    pages, found = pages[~pages.doc.isin(shared)], found[~found.doc.isin(shared)]
    labelled = label(found, tables)
    names = measures(labelled)
    model = fit(labelled, names)
    print(
        f"fitted to {len(pages)} pages, {pages.table.sum()} with a table: "
        f"{len(labelled)} candidates, {labelled.table.sum()} of them tables"
    )

    report("test", test_pages, test_found, model.predict_proba(test_found[names])[:, 1])
    for name, folder in (pair.split("=", 1) for pair in args.also):
        other_pages, other_found, _ = read(Path(folder))
        report(name, other_pages, other_found, model.predict_proba(other_found[names])[:, 1])

    checks = test_found.sample(24, random_state=7)
    OUT.write_text(rust(model, names, checks))
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
