use super::*;

#[test]
fn button_edges_keep_the_same_weight_through_rounded_corners() {
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 3.0] {
        let (w, h) = ((30.0 * scale).round() as u32, (28.0 * scale).round() as u32);
        let rim = scale.round() as u32;
        for (outside, border) in [
            ([255, 255, 255], [181, 200, 238]),
            ([27, 28, 31], [233, 84, 32]),
            ([39, 39, 39], [0, 120, 212]),
        ] {
            let fill = [75, 42, 33];
            let colors = Palette { outside, border, top: fill, bottom: fill, text: outside };
            let image = render(w, h, scale, Segment::Single, colors);
            let pixel = |x, y| {
                let i = ((y * w + x) * 4_u32) as usize;
                assert_eq!(image[i + 3], 255);
                [image[i + 2], image[i + 1], image[i]]
            };
            for y in 0..h / 2 {
                for x in 0..w / 2 {
                    let c = pixel(x, y);
                    assert_eq!(c, pixel(w - 1 - x, y));
                    assert_eq!(c, pixel(x, h - 1 - y));
                    assert_eq!(c, pixel(w - 1 - x, h - 1 - y));
                    if x < rim || y < rim { assert_eq!(c, outside); }
                }
            }
            assert_eq!(pixel(rim, rim), outside);
            assert_eq!(pixel(rim, h / 2), border);
            assert_eq!(pixel(w / 2, rim), border);
            assert_eq!(pixel(w / 2, 2 * rim), fill);
        }
    }
}

#[test]
fn connected_faces_keep_a_single_shared_seam() {
    let colors = palette(State { selected: true, ..Default::default() }, [255; 3]);
    for (segment, start, end) in [
        (Segment::First, colors.outside, colors.border),
        (Segment::Middle, colors.top, colors.border),
        (Segment::Last, colors.top, colors.outside),
    ] {
        let image = render(30, 28, 1.0, segment, colors);
        let row = &image[14 * 30 * 4..15 * 30 * 4];
        assert_eq!([row[2], row[1], row[0]], start);
        assert_eq!([row[118], row[117], row[116]], end);
    }
}
