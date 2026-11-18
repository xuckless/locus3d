// three's render-list sorts (WebGLRenderLists.js painterSortStable / reversePainterSortStable, and the WebGPU
// RenderList.js variants without the material keys), as a stable bottom-up merge sort over item indices.
package drawlist

import "../transform"

transform_multiply :: transform.multiply

// a before b? Opaque: groupOrder, renderOrder, (WebGL: material.id), z, id; transparent and transmissive: the same
// with z reversed and no material key. Ties keep push order.
@(private)
before :: proc "contextless" (a, b: ^Item, kind: List_Kind, opaque: Opaque_Sort) -> bool {
	if a.group_order != b.group_order do return a.group_order < b.group_order
	if a.render_order != b.render_order do return a.render_order < b.render_order
	if kind == .Opaque {
		if opaque == .WebGL && a.material_id != b.material_id do return a.material_id < b.material_id
		if a.z != b.z do return a.z < b.z
	} else {
		if a.z != b.z do return a.z > b.z
	}
	if a.id != b.id do return a.id < b.id
	return a.seq < b.seq
}

sort :: proc "contextless" (list: ^Render_List, opaque: Opaque_Sort) {
	for kind in List_Kind {
		n := list.counts[kind]
		keys := list.order[kind][:n]
		if n < 2 || sorted(list, keys, kind, opaque) do continue
		merge_sort(list, keys, list.scratch[:n], kind, opaque)
	}
}

// Frames usually keep last frame's order: one linear check skips the sort.
@(private)
sorted :: proc "contextless" (list: ^Render_List, keys: []u32, kind: List_Kind, opaque: Opaque_Sort) -> bool {
	for i in 1 ..< len(keys) {
		if before(&list.items[keys[i]], &list.items[keys[i - 1]], kind, opaque) do return false
	}
	return true
}

@(private)
merge_sort :: proc "contextless" (list: ^Render_List, keys, scratch: []u32, kind: List_Kind, opaque: Opaque_Sort) {
	n := len(keys)
	src, dst := keys, scratch
	for width := 1; width < n; width *= 2 {
		for lo := 0; lo < n; lo += 2 * width {
			mid := min(lo + width, n)
			hi := min(lo + 2 * width, n)
			i, j, k := lo, mid, lo
			for i < mid && j < hi {
				if before(&list.items[src[j]], &list.items[src[i]], kind, opaque) {
					dst[k] = src[j]
					j += 1
				} else {
					dst[k] = src[i]
					i += 1
				}
				k += 1
			}
			for i < mid { dst[k] = src[i]; i += 1; k += 1 }
			for j < hi { dst[k] = src[j]; j += 1; k += 1 }
		}
		src, dst = dst, src
	}
	if raw_data(src) != raw_data(keys) do copy(keys, src)
}
