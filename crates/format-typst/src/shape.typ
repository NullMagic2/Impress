// Shape geometry uses points in a unit square. The frame controls physical size.
#let impress-shape(
  preset, paths, width: 40mm, height: 40mm, position: (0mm, 0mm),
  reference: "inline", alignment: left, page-origin: (0mm, 0mm),
  fill: none, outline: none, outline-type: "solid", outline-width: 1pt,
  rotation: 0deg, start-arrow: none, end-arrow: none, ends: (),
) = {
  let dash-unit = calc.max(outline-width, calc.min(width, height) * 3 / 512)
  let (dash, cap) = (
    solid: (none, "butt"),
    square-dots: ((1, 1.4), "butt"),
    round-dots: ((0.05, 2.2), "round"),
    short-dashes: ((3, 2), "butt"),
    long-dashes: ((7, 3), "butt"),
    rounded-dashes: ((4, 2.8), "round"),
    dash-dot: ((5, 2, 1, 2), "butt"),
    dash-dot-dot: ((5, 2, 1, 2, 1, 2), "butt"),
  ).at(outline-type)
  let stroke(paint) = if paint != none {
    (paint: paint, thickness: outline-width, cap: cap,
      dash: if dash != none { dash.map(n => n * dash-unit) })
  }
  let path-fill(path) = if path.fill-color == auto {
    if path.fill { fill }
  } else { path.fill-color }
  let path-outline(path) = if path.outline-color == auto {
    if path.stroke { outline }
  } else { path.outline-color }
  let (sin, cos) = (calc.sin(rotation), calc.cos(rotation))
  let bounds = calc.abs(cos) + calc.abs(sin)
  let arrow-scale = calc.max(3 / 512, outline-width / calc.min(width, height))
  let has-arrows = ends.len() == 2 and (start-arrow != none or end-arrow != none)
  let has-outline = paths.any(path => path-outline(path) != none)
  let inset = calc.min(0.45, if not has-outline { 3 / 512 } else if has-arrows {
    calc.max(3 / 512, arrow-scale * 2.6 + 1 / 512)
  } else {
    calc.max(3 / 512, outline-width / calc.min(width, height) / 2 + 0.5 / 512)
  })
  let to-frame(x, y) = {
    let (x, y) = ((x - 0.5) * (1 - 2 * inset), (y - 0.5) * (1 - 2 * inset))
    ((0.5 + (x * cos - y * sin) / bounds) * width,
      (0.5 + (x * sin + y * cos) / bounds) * height)
  }
  let draw(path, fill, stroke) = place(top + left, curve(fill: fill, stroke: stroke, ..(path)(to-frame)))
  let arrow(spec, style, paint) = {
    if spec == none or style == none { return }
    let (x, y, ux, uy) = spec
    let at(along, across) = to-frame(
      x + (ux * along - uy * across) * arrow-scale / (1 - 2 * inset),
      y + (uy * along + ux * across) * arrow-scale / (1 - 2 * inset),
    )
    let diamond = style == "diamond"
    let open = style == "open"
    let base = if diamond { 2.25 } else { 4.5 }
    draw(point => (
      curve.move(at(base, 2.1)), curve.line(at(0, 0)), curve.line(at(base, -2.1)),
      ..(if diamond { (curve.line(at(4.5, 0)),) } else { () }),
      ..(if open { () } else { (curve.close(),) }),
    ), if not open { paint }, if open {
      (paint: paint, thickness: outline-width, cap: "round")
    })
  }
  let artwork = box(width: width, height: height, {
    for path in paths {
      let paint = path-fill(path)
      if paint != none { draw(path.draw, paint, none) }
    }
    for inherited in (true, false) {
      for path in paths.filter(path => (path.outline-color == auto) == inherited) {
        let paint = path-outline(path)
        if paint != none { draw(path.draw, none, stroke(paint)) }
      }
    }
    if has-arrows and path-outline(paths.first()) != none {
      let paint = path-outline(paths.first())
      arrow(ends.first(), start-arrow, paint)
      arrow(ends.last(), end-arrow, paint)
    }
  })
  let (x, y) = position
  if reference == "page" {
    place(top + left, dx: x - page-origin.first(), dy: y - page-origin.last(), artwork)
  } else if reference == "paragraph" {
    place(left, dx: x, dy: y, artwork)
  } else if reference == "block" {
    align(alignment, block(move(dx: x, dy: y, artwork)))
  } else {
    box(width: width, height: height, move(dx: x, dy: y, artwork))
  }
}
