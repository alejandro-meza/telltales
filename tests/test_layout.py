"""Blocks, width detection and the greedy reflow.

The line is grouped into blocks that travel together; a terminal too narrow for
one row gets as many rows as it needs. Everything here is measured in cells, so
the assertions use `cell_len` rather than `len` — the bars are wide glyphs.
"""

from __future__ import annotations

import io

import pytest

from .conftest import payload

# ── width detection ───────────────────────────────────────────────────────────


def test_width_comes_from_columns_less_the_margin(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "120")
    assert tt.terminal_width() == 120 - tt.WIDTH_MARGIN


@pytest.mark.parametrize("value", ["", "   ", "wide", "-1", "12.5"])
def test_unusable_columns_reads_as_unknown(tt, monkeypatch, value):
    monkeypatch.setenv("COLUMNS", value)
    assert tt.terminal_width() is None


def test_no_columns_at_all_reads_as_unknown(tt, monkeypatch):
    monkeypatch.delenv("COLUMNS", raising=False)
    assert tt.terminal_width() is None


def test_a_terminal_narrower_than_the_margin_reads_as_unknown(tt, monkeypatch):
    """Better one long row than a width of zero to pack against."""
    monkeypatch.setenv("COLUMNS", str(tt.WIDTH_MARGIN))
    assert tt.terminal_width() is None


# ── blocks ────────────────────────────────────────────────────────────────────


def test_the_line_splits_into_the_three_blocks(tt):
    data = payload(
        context_window={"used_percentage": 17},
        rate_limits={"five_hour": {"used_percentage": 18}, "seven_day": {"used_percentage": 1}},
    )
    identity, session, rig = tt.build_blocks(data, tt.DEFAULTS)
    assert "Opus 5" in identity.plain
    assert "ctx:" in session.plain and "5h:" in session.plain
    assert "codex" in rig.plain and "skills" in rig.plain


def test_an_empty_block_is_dropped_not_left_blank(tt):
    """No context and no rate limits means no session block at all."""
    blocks = tt.build_blocks(payload(), tt.DEFAULTS)
    assert all("ctx:" not in b.plain for b in blocks)
    assert len(blocks) == 2


def test_a_section_no_block_claims_still_reaches_the_line(tt, monkeypatch):
    monkeypatch.setattr(tt, "BLOCKS", [("identity", ("prompt",))])
    blocks = tt.build_blocks(payload(), tt.DEFAULTS)
    assert "Opus 5" in blocks[-1].plain


def test_blocks_carry_no_dangling_separator(tt):
    for block in tt.build_blocks(payload(), tt.DEFAULTS):
        assert not block.plain.startswith("|")
        assert not block.plain.rstrip().endswith("|")


# ── packing ───────────────────────────────────────────────────────────────────


def _blocks(tt, *widths):
    return [tt.Segment("x" * w) for w in widths]


def test_everything_on_one_row_when_it_fits(tt):
    packed = tt.pack(_blocks(tt, 10, 10, 10), width=100)
    assert len(packed) == 1
    assert packed[0].plain == "xxxxxxxxxx | xxxxxxxxxx | xxxxxxxxxx"


def test_packing_is_greedy_not_all_or_nothing(tt):
    """Two blocks fit together, the third does not: two rows, not three."""
    packed = tt.pack(_blocks(tt, 10, 10, 10), width=25)
    assert [p.plain for p in packed] == ["xxxxxxxxxx | xxxxxxxxxx", "xxxxxxxxxx"]


def test_one_block_per_row_when_nothing_pairs(tt):
    assert len(tt.pack(_blocks(tt, 10, 10, 10), width=12)) == 3


def test_a_block_wider_than_the_terminal_overflows_instead_of_splitting(tt):
    packed = tt.pack(_blocks(tt, 50), width=10)
    assert len(packed) == 1
    assert packed[0].cell_len == 50


def test_no_row_exceeds_the_width(tt):
    for width in (20, 25, 40, 60):
        for row in tt.pack(_blocks(tt, 10, 12, 8, 15), width):
            assert row.cell_len <= width


def test_packing_does_not_mutate_the_blocks_it_is_given(tt):
    blocks = _blocks(tt, 10, 10)
    tt.pack(blocks, width=100)
    assert [b.cell_len for b in blocks] == [10, 10]


def test_nothing_to_pack_yields_no_rows(tt):
    assert tt.pack([], width=80) == []


# ── layout resolution ─────────────────────────────────────────────────────────


def test_single_layout_never_reflows(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "40")
    cfg = dict(tt.DEFAULTS, layout=tt.LAYOUT_SINGLE)
    assert len(tt.build_lines(payload(), cfg)) == 1


def test_an_unknown_width_falls_back_to_one_row(tt, monkeypatch):
    monkeypatch.delenv("COLUMNS", raising=False)
    assert len(tt.build_lines(payload(), tt.DEFAULTS)) == 1


def test_an_unknown_layout_value_reflows_like_the_default(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "40")
    cfg = dict(tt.DEFAULTS, layout="sideways")
    assert len(tt.build_lines(payload(), cfg)) > 1


def test_a_wide_terminal_still_gets_one_row(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "300")
    assert len(tt.build_lines(payload(), tt.DEFAULTS)) == 1


def test_one_row_matches_what_build_line_would_have_printed(tt, monkeypatch):
    """The reflow must be invisible when it has nothing to do."""
    monkeypatch.setenv("COLUMNS", "300")
    rows = tt.build_lines(payload(), tt.DEFAULTS)
    assert rows[0].plain == tt.build_line(payload(), tt.DEFAULTS).plain


# ── end to end ────────────────────────────────────────────────────────────────


def test_narrow_terminal_prints_several_rows(tt, monkeypatch, capsys):
    monkeypatch.setenv("COLUMNS", "50")
    monkeypatch.setattr("sys.stdin", io.StringIO('{"cwd":"/tmp/a-fairly-long-project-name"}'))
    assert tt.main([]) == 0
    out = capsys.readouterr().out
    assert "\n" in out
    assert not out.endswith("\n")  # no trailing blank row


def test_wide_terminal_prints_a_single_row(tt, monkeypatch, capsys):
    monkeypatch.setenv("COLUMNS", "300")
    monkeypatch.setattr("sys.stdin", io.StringIO('{"cwd":"/tmp"}'))
    assert tt.main([]) == 0
    assert "\n" not in capsys.readouterr().out
