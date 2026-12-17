use super::*;
use Kind::*;
use render::chart::swatch;
pub(super) const TYPES: [(Kind, &str, usize, usize); 9] = [
    (Column, "Column", 0, 0),
    (Bar, "Bar", 0, 1),
    (Line, "Line", 1, 5),
    (Area, "Area", 1, 4),
    (Pie, "Pie", 2, 0),
    (Doughnut, "Doughnut", 3, 3),
    (Scatter, "Scatter", 4, 5),
    (Radar, "Radar", 5, 2),
    (Stacked, "Stacked", 0, 0),
];
pub(super) const PRESETS: [&str; 6] = ["Festival", "Citrus", "Ocean", "Sunset", "Forest", "Berry"];
pub(super) const NAMES: [&str; 6] = [
    "Book sales",
    "Library visits",
    "Book genres",
    "Event budget",
    "Study time",
    "Skills review",
];
pub(super) fn sample(index: usize, kind: Kind, palette: usize) -> Chart {
    let (title, subtitle, table) = match index {
        1 => (
            "Library visits",
            "Weekly visitors by branch",
            "Week|Central|North\n1|1800|800\n2|1500|1050\n3|2300|1400\n4|2100|1250\n5|2800|1800",
        ),
        2 => (
            "Readers’ favorite genres",
            "Library survey · Votes by genre",
            "Genre|Votes\nFiction|360\nHistory|240\nScience|190\nTravel|130\nPoetry|80",
        ),
        3 => (
            "Event budget",
            "Planned spending in US dollars",
            "Item|Amount\nVenue|3200\nCatering|2200\nTravel|1600\nSupplies|900\nOther|600",
        ),
        4 => (
            "Study time and exam results",
            "Study hours (horizontal) and exam scores (vertical)",
            "Hours|Class A|Class B\n1|45|34\n1.5|58|42\n2|51|62\n3|69|50\n4|65|74\n4.5|81|60\n5|72|83\n6|88|67\n7|83|95\n8|96|88",
        ),
        5 => (
            "Team skills review",
            "Average scores out of 10",
            "Skill|Team A|Team B\nPlanning|9|6\nWriting|7|9\nResearch|8|5\nDesign|5|8\nEditing|9|6\nDelivery|8|9",
        ),
        _ => (
            "Monthly book sales",
            "Copies sold by format · January – June 2026",
            "Month|Printed|E-book|Audio\nJan|840|460|280\nFeb|1120|620|420\nMar|960|740|350\nApr|1380|890|540\nMay|1250|780|670\nJun|1680|1140|820",
        ),
    };
    let cells = table
        .lines()
        .map(|line| {
            line.split('|')
                .map(|key| {
                    // The translated noun differs from the Print command in the File menu.
                    if key == "Printed" && crate::i18n::language() == crate::i18n::Language::English
                    {
                        "Print".to_owned()
                    } else {
                        text(key)
                    }
                })
                .collect()
        })
        .collect();
    Chart {
        kind,
        title: text(title),
        subtitle: text(subtitle),
        cells,
        palette,
        series_colors: vec![],
        slice_colors: vec![],
        labels: false,
        legend: true,
        grid: true,
        rotation: 0.,
    }
}

pub(super) fn icon(kind: Kind, palette: usize) -> String {
    let [a, b, c, d] = [0, 1, 2, 3].map(|i| plot::hex(swatch(palette, i)));
    let mut s = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="72" height="54">"#);
    match kind {
        Column | Stacked => {
            for (i, h) in [24, 34, 28, 42].into_iter().enumerate() {
                let x = i * 17 + 3;
                if kind == Column {
                    for (j, color) in [&a, &b, &c].iter().enumerate() {
                        let height = h * (10 - 3 * j) / 10;
                        s += &format!(
                            r#"<rect x="{}" y="{}" width="5" height="{height}" rx="1" fill="{color}"/>"#,
                            x + j * 6,
                            48 - height
                        );
                    }
                } else {
                    for (j, color) in [&a, &b, &c].iter().enumerate() {
                        s += &format!(
                            r#"<rect x="{x}" y="{}" width="13" height="{}" rx="1" fill="{color}"/>"#,
                            48 - h * (j + 1) / 3,
                            h / 3 - 1
                        );
                    }
                }
            }
        }
        Bar => {
            for (i, w) in [54, 36, 62].into_iter().enumerate() {
                for (j, color) in [&a, &b, &c].iter().enumerate() {
                    s += &format!(
                        r#"<rect x="6" y="{}" width="{}" height="4" rx="1" fill="{color}"/>"#,
                        5 + i * 16 + j * 5,
                        w * (10 - 2 * j) / 10
                    )
                }
            }
        }
        Line | Area => {
            for (color, pts) in [
                (&a, "4 34L20 16L35 23L51 9L68 15"),
                (&b, "4 43L20 34L35 38L51 26L68 31"),
            ] {
                if kind == Area {
                    s += &format!(r#"<path d="M{pts}V48H4Z" fill="{color}" opacity=".33"/>"#)
                }
                s += &format!(
                    r#"<path d="M{pts}" fill="none" stroke="{color}" stroke-width="3" stroke-linejoin="round"/>"#
                );
            }
        }
        Pie | Doughnut => {
            let r = if kind == Pie { 11.5 } else { 17. };
            let mut start = 0.;
            for (frac, color) in [(0.4, a), (0.27, b), (0.19, c), (0.14, d)] {
                let len = std::f64::consts::TAU * r;
                s += &format!(
                    r#"<circle cx="36" cy="27" r="{r}" fill="none" stroke="{color}" stroke-width="{}" stroke-dasharray="{} {len}" stroke-dashoffset="{}" transform="rotate(-90 36 27)"/>"#,
                    if kind == Pie { 23 } else { 12 },
                    len * frac - 1.,
                    -start
                );
                start += len * frac;
            }
        }
        Scatter => {
            for (i, (x, y)) in [
                (7, 41),
                (14, 27),
                (22, 39),
                (25, 20),
                (35, 30),
                (43, 14),
                (46, 24),
                (53, 10),
                (60, 18),
                (65, 6),
            ]
            .into_iter()
            .enumerate()
            {
                let color = if i % 2 == 0 { &a } else { &b };
                s += &format!(r#"<circle cx="{x}" cy="{y}" r="3.4" fill="{color}"/>"#)
            }
        }
        Radar => {
            for (color, pts) in [
                (a, "36 4 48 20 56 39 36 42 16 39 24 20"),
                (b, "36 16 56 15 46 33 36 50 26 33 16 15"),
            ] {
                s += &format!(
                    r#"<polygon points="{pts}" stroke="{color}" stroke-width="2" fill="{color}" fill-opacity=".24"/>"#
                )
            }
        }
    }
    s + "</svg>"
}
