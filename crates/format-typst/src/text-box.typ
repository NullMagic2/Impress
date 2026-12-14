// Inline boxes follow the text. Other positions are measured from the
// paragraph's left edge and top, or from the physical page's top left.
#let impress-text-box(
  width: 60mm, height: 28mm, reference: "inline", position: (0mm, 0mm),
  page-origin: (0mm, 0mm), fill: none, outline: none, body,
) = {
  let panel = box(
    width: width, height: height, baseline: bottom, clip: true,
    inset: 3.6pt, fill: fill,
    stroke: if outline != none { (paint: outline, thickness: 0.75pt) },
    body,
  )
  let (x, y) = position
  if reference == "page" {
    place(top + left, dx: x - page-origin.first(), dy: y - page-origin.last(), panel)
  } else if reference == "paragraph" {
    place(left, dx: x, dy: y, panel)
  } else {
    move(dx: x, dy: y, panel)
  }
}
