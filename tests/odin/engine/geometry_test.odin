// Unit tests for the geometry side of the engine core: three's draw-range rule (core/drawlist) and attribute records
// reaching the render copies through a commit (core/frame).
package engine_test

import "core:testing"
import "../../../core/abi"
import "../../../core/drawlist"
import "../../../core/frame"
import "../../../core/scene"

NAN :: f64(0h7FF8000000000000)

@(private = "file")
record :: proc(start, count: f64) -> abi.Geometry_Record {
	return {draw_start = start, draw_count = count}
}

@(private = "file")
grouped :: proc(start, count: f64) -> drawlist.Item {
	return {has_group = true, group_start = start, group_count = count}
}

@(test)
draw_range_follows_three :: proc(t: ^testing.T) {
	Case :: struct {
		g:          abi.Geometry_Record,
		item:       drawlist.Item,
		data_count: f64,
		want:       drawlist.Draw_Range,
		ok:         bool,
	}
	INF := drawlist.INF
	cases := []Case{
		{record(0, INF), {}, 6, {0, 6}, true}, // default range: everything
		{record(3, 6), {}, 12, {3, 6}, true},
		{record(3, INF), {}, 12, {3, 9}, true},
		{record(0, 0), {}, 12, {0, 0}, true}, // empty: three issues no triangles
		{record(-5, 8), {}, 12, {0, 3}, true}, // start clamped to 0, end kept
		{record(14, 5), {}, 12, {}, false}, // starts past the data: negative count, skipped
		{record(0, 7.5), {}, 12, {0, 7}, true}, // fractional count truncates (GL conversion)
		{record(0, INF), {}, INF, {}, false}, // no position and no index: infinite count, skipped
		{record(NAN, 3), {}, 12, {0, 0}, true}, // NaN propagates through Math.max, converted to 0
		{record(0, INF), grouped(3, 3), 12, {3, 3}, true}, // one group's range
		{record(4, 1), grouped(3, 3), 12, {4, 1}, true}, // drawRange inside the group
		{record(0, INF), grouped(10, INF), 12, {10, 2}, true}, // group count Infinity: up to the data
		{record(2, 3), grouped(8, 2), 12, {}, false}, // group outside the draw range: negative count, skipped
	}
	for c, i in cases {
		g := c.g
		item := c.item
		got, ok := drawlist.draw_range(&g, &item, c.data_count)
		testing.expectf(t, ok == c.ok && (!ok || got == c.want), "case %d: got %v %v, want %v %v", i, got, ok, c.want, c.ok)
	}
}

@(test)
attribute_records_reach_the_render_copy :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	chunk := scene.attribute_chunk(w.pools, 0)
	testing.expect(t, chunk != nil)
	chunk.snap[0].record[5] = {generation = 2, count = 7.5}
	chunk.dirty[0].record.words[0] = 1 << 5
	frame.apply(w.channel, 0, w.pools, w.graph, &w.frame, w.scratch)
	testing.expect_value(t, chunk.render.record[5], abi.Attribute_Record{generation = 2, count = 7.5})
	testing.expect_value(t, chunk.dirty[0].record.words[0], 0)
	testing.expect_value(t, drawlist.attribute(w.pools, 6), &chunk.render.record[5])
}
