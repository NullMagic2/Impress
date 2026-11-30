use super::*;
fn rectangle(x0:f32, x1:f32, y0:f32, y1:f32)->Outline {
    let mut o=Outline::default();o.move_to(x0,y0);o.line_to(x1,y0);o.line_to(x1,y1);o.line_to(x0,y1);o.close();o
}
#[test] fn close_shapes_are_not_forced_to_overlap() {
    let stem=rectangle(0.0,500.0,0.0,700.0);
    let delta=pair_adjustment(&stem,&stem,5.1,0.0,0.0,0.01,10.0).unwrap();
    assert!(delta >= 0.0);
}

#[test]
fn optical_spacing_has_no_script_whitelist() {
    for c in ['Α', 'Ά', 'ω', 'ΰ', 'Ж', 'Я', 'A', '"', 'ع', 'क', '漢', 'א', 'ก'] { assert!(optically_spaced(c), "{c}"); }
    for c in [' ', '\n', '\t'] { assert!(!optically_spaced(c), "{c}"); }
}

#[test]
fn optical_greek_changes_advances_but_preserves_clusters_and_accent_placement() {
    use crate::shaping::{shape_text, ShapeOptions};
    let fixture = include_bytes!("../fixtures/neo-aegean/NeoAegean-Regular.otf");
    let text = "ΑΥΤΟ ΤΑ ΑΤ ΛΑ ΥΑ Ίδια Έτσι Α\u{301}λφα";
    let metrics = shape_text(fixture, 0, text, &ShapeOptions::default()).unwrap();
    let mut options = ShapeOptions::default(); options.typography.kerning_mode = model::KerningMode::Optical;
    let optical = shape_text(fixture, 0, text, &options).unwrap();
    assert_eq!(metrics.glyphs.len(), optical.glyphs.len());
    assert!(metrics.glyphs.iter().zip(&optical.glyphs).any(|(a,b)| (a.x_advance_pt-b.x_advance_pt).abs()>0.0001));
    for (a,b) in metrics.glyphs.iter().zip(&optical.glyphs) {
        assert_eq!((a.glyph_id,a.cluster,a.x_offset_pt,a.y_offset_pt),(b.glyph_id,b.cluster,b.x_offset_pt,b.y_offset_pt));
        assert!(b.x_advance_pt>=0.0);
    }
}

#[test]
fn arial_optical_greek_when_installed() {
    use crate::shaping::{shape_text, ShapeOptions};
    let Ok(font) = std::fs::read("/usr/share/fonts/truetype/msttcorefonts/Arial.ttf") else { return; };
    let mut changed = 0;
    for text in ["Ας υποθέσουμε ότι έχεις έναν χάρτη", "Έτσι είναι η κατάσταση με Βίλα Βέλια", "Όλο αυτό το διάστημα, το αποστραγγιστικό κανάλι"] {
        let metrics = shape_text(&font,0,text,&ShapeOptions::default()).unwrap();
        let mut options=ShapeOptions::default(); options.typography.kerning_mode=model::KerningMode::Optical;
        let optical=shape_text(&font,0,text,&options).unwrap();
        assert_eq!(metrics.glyphs.len(),optical.glyphs.len());
        assert!(metrics.glyphs.iter().zip(&optical.glyphs).any(|(a,b)|(a.x_advance_pt-b.x_advance_pt).abs()>0.0001), "{text}");
        changed+=1;
    }
    assert_eq!(changed,3);
}

#[test]
fn multilingual_optical_spacing_preserves_shaping_clusters_and_joining() {
    use crate::shaping::{shape_text, ShapeOptions, TextDirection};
    let Ok(font)=std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf") else {return;};
    for (text,direction) in [
        ("Α\u{301}λφα Жёлтый a\u{301}e\u{308}",TextDirection::LeftToRight),
        ("سلام العربية",TextDirection::RightToLeft),
        ("שָׁלוֹם עברית",TextDirection::RightToLeft),
        ("👩\u{200d}💻 🇬🇷",TextDirection::LeftToRight),
    ] {
        let mut options=ShapeOptions::default();options.direction=direction;
        let metrics=shape_text(&font,0,text,&options).unwrap();
        options.typography.kerning_mode=model::KerningMode::Optical;
        let optical=shape_text(&font,0,text,&options).unwrap();
        assert_eq!(metrics.glyphs.len(),optical.glyphs.len(),"{text}");
        for (a,b) in metrics.glyphs.iter().zip(&optical.glyphs) {
            assert_eq!((a.glyph_id,a.cluster,a.x_offset_pt,a.y_offset_pt),(b.glyph_id,b.cluster,b.x_offset_pt,b.y_offset_pt),"{text}");
        }
        for (index,pair) in metrics.glyphs.windows(2).enumerate() {
            let unsafe_boundary=if pair[0].cluster<pair[1].cluster{pair[1].unsafe_to_break}else{pair[0].unsafe_to_break};
            if unsafe_boundary || pair[0].cluster==pair[1].cluster {
                assert_eq!(pair[0].x_advance_pt,optical.glyphs[index].x_advance_pt,"joined/cluster boundary in {text}");
            }
        }
    }
}
