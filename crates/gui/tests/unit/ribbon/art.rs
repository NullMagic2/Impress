use super::*;
#[test]
fn dark_art_preserves_coverage_color_and_internal_strokes() {
    let pixels = dark_artwork(&[50,50,50,220, 255,255,255,255, 240,90,150,130], false);
    assert!(pixels[0] > 220 && pixels[4] < 70 && pixels[8] > pixels[9] + 100);
    assert_eq!([pixels[3],pixels[7],pixels[11]], [220,255,130]);
    for side in [16, 20, 32, 48] {
        let table = ribbon_raster("table", side, side, false, true).unwrap();
        let classic = raster("table", side, side, false).unwrap();
        assert_ne!(table, classic);
        assert!(table.chunks_exact(4).zip(classic.chunks_exact(4)).all(|(a,b)| a[3]==b[3]));
        assert!(table.chunks_exact(4).any(|p| p[3] > 180 && p[0] > 130));
        assert!(table.chunks_exact(4).any(|p| p[3] > 180 && p[0] < 90));
    }
}
