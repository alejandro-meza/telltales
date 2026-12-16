"""Blocks, width detection and the greedy reflow.

The line is grouped into blocks that travel together; a terminal too narrow for
one row gets as many rows as it needs. Everything here is measured in cells, so
the assertions use `cell_len` rather than `len` — the bars are wide glyphs.
"""

from __future__ import annotations

import io
import json

import pytest

from .conftest import payload


@pytest.fixture
def layout_payload(isolated_home, tmp_path):
    """A project with the Codex plugin enabled and no profile-installed skills."""
    project = tmp_path / "project"
    settings = project / ".claude" / "settings.json"
    settings.parent.mkdir(parents=True)
    settings.write_text(json.dumps({"enabledPlugins": {"codex@test": True}}), encoding="utf-8")
    return payload(cwd=str(project), workspace={"project_dir": str(project)})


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


def test_the_line_splits_into_blocks(tt, layout_payload):
    data = layout_payload
    data.update(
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


def test_duration_is_a_block_of_its_own(tt, monkeypatch, layout_payload):
    """The one section a row can shed: the rig block has no bars to compress."""
    monkeypatch.setattr(
        tt,
        "SECTIONS",
        [("codex", tt.render_codex), ("duration", lambda *_: tt.Segment("⏱ 1h2m"))],
    )
    rig, duration = tt.build_blocks(layout_payload, tt.DEFAULTS)
    assert "codex" in rig.plain
    assert duration.plain == "⏱ 1h2m"


def test_the_clock_leaves_the_rig_row_only_when_it_must(tt, monkeypatch, layout_payload):
    monkeypatch.setattr(
        tt,
        "SECTIONS",
        [("codex", tt.render_codex), ("duration", lambda *_: tt.Segment("⏱ 1h2m"))],
    )
    blocks = tt.build_blocks(layout_payload, tt.DEFAULTS)
    together = sum(b.cell_len for b in blocks) + tt.SEPARATOR.cell_len
    assert len(tt.pack(blocks, together)) == 1
    assert len(tt.pack(blocks, together - 1)) == 2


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


# ── bar compression ───────────────────────────────────────────────────────────


def busy() -> dict:
    """A payload with all three bars: one for context, two for rate limits."""
    return payload(
        context_window={"used_percentage": 12, "current_usage": {"input_tokens": 119000}},
        rate_limits={"five_hour": {"used_percentage": 14}, "seven_day": {"used_percentage": 45}},
    )


def bar_cells(tt, row) -> int:
    return row.plain.count(tt.BAR_FILLED) + row.plain.count(tt.BAR_EMPTY)


def session_row(tt, rows):
    return next(row for row in rows if "ctx:" in row.plain)


def test_bar_width_defaults_to_the_full_size(tt):
    assert tt.bar_width(tt.DEFAULTS) == tt.BAR_WIDTH


@pytest.mark.parametrize("value", ["8", None, True, 3.5])
def test_a_bar_width_that_is_not_an_int_is_ignored(tt, value):
    assert tt.bar_width({"_bar_width": value}) == tt.BAR_WIDTH


@pytest.mark.parametrize("value,expected", [(1, "MIN_BAR_WIDTH"), (99, "BAR_WIDTH"), (7, 7)])
def test_bar_width_is_clamped_to_the_drawable_range(tt, value, expected):
    wanted = getattr(tt, expected) if isinstance(expected, str) else expected
    assert tt.bar_width({"_bar_width": value}) == wanted


def test_bars_are_counted_from_the_glyphs(tt):
    row = tt.join([tt.bar(10), tt.bar(20), tt.bar(30)])
    assert tt.bars_in(row) == 3


def test_a_row_without_bars_is_counted_as_none(tt):
    assert tt.bars_in(tt.Segment("codex | kimi | handoff")) == 0


def test_a_wide_terminal_leaves_the_bars_at_full_size(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "400")
    rows = tt.build_lines(busy(), tt.DEFAULTS)
    assert bar_cells(tt, session_row(tt, rows)) == 3 * tt.BAR_WIDTH


def test_the_bars_give_up_exactly_what_the_overflow_needs(tt, monkeypatch):
    """One column short costs one cell of resolution, not the whole bar.

    Measured against the session *block*, not a rendered row: at a width where
    everything still packs onto one row there is no overflow to correct.
    """
    session = next(b for b in tt.build_blocks(busy(), tt.DEFAULTS) if "ctx:" in b.plain)
    monkeypatch.setenv("COLUMNS", str(session.cell_len - 1 + tt.WIDTH_MARGIN))
    row = session_row(tt, tt.build_lines(busy(), tt.DEFAULTS))
    assert bar_cells(tt, row) == 3 * (tt.BAR_WIDTH - 1)


def test_compression_makes_the_row_fit(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "53")
    row = session_row(tt, tt.build_lines(busy(), tt.DEFAULTS))
    assert row.cell_len <= 53 - tt.WIDTH_MARGIN
    assert bar_cells(tt, row) < 3 * tt.BAR_WIDTH


def test_every_bar_narrows_by_the_same_amount(tt, monkeypatch):
    """Bars are read against each other; two scales on one line is a lie."""
    monkeypatch.setenv("COLUMNS", "53")
    row = session_row(tt, tt.build_lines(busy(), tt.DEFAULTS))
    assert bar_cells(tt, row) % 3 == 0


def test_the_bars_never_go_below_the_floor(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "24")
    row = session_row(tt, tt.build_lines(busy(), tt.DEFAULTS))
    assert bar_cells(tt, row) == 3 * tt.MIN_BAR_WIDTH


def test_a_row_with_nothing_to_give_is_left_alone(tt):
    """An overflowing row of plain text must not trigger a pointless render."""
    rows = [tt.Segment("x" * 80)]
    assert tt.compress_to_fit(payload(), tt.DEFAULTS, 40, rows) is rows


def test_rows_that_already_fit_are_returned_untouched(tt):
    rows = [tt.Segment("short")]
    assert tt.compress_to_fit(busy(), tt.DEFAULTS, 200, rows) is rows


def test_single_layout_keeps_the_bars_at_full_size(tt, monkeypatch):
    monkeypatch.setenv("COLUMNS", "40")
    cfg = dict(tt.DEFAULTS, layout=tt.LAYOUT_SINGLE)
    (row,) = tt.build_lines(busy(), cfg)
    assert bar_cells(tt, row) == 3 * tt.BAR_WIDTH
